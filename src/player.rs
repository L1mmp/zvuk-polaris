use crate::{Bus, Msg, api::Result};
use rodio::{ChannelCount, Decoder, SampleRate, Source, source::SeekError};
use rustfft::{FftPlanner, num_complex::Complex32};
use std::{
    num::NonZeroUsize,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    time::Duration,
};
use stream_download::{
    Settings, StreamDownload,
    http::{HttpStream, HttpStreamError},
    storage::{bounded::BoundedStorageProvider, memory::MemoryStorageProvider},
};

pub type Audio = Box<dyn Source + Send>;
pub fn file(path: &Path) -> Result<Audio> {
    let f =
        std::fs::File::open(path).map_err(|_| format!("Файл недоступен: {}", path.display()))?;
    Decoder::try_from(f)
        .map(|d| Box::new(d) as Audio)
        .map_err(|_| "Не удалось декодировать файл.".into())
}
pub fn stream(url: String) -> Result<Audio> {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    static CLIENT: std::sync::OnceLock<Result<reqwest::Client>> = std::sync::OnceLock::new();
    let runtime = RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    });
    // Keep the connection pool separate from the authenticated API client. A
    // per-read timeout also bounds a stalled Range request during a seek.
    let client = CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .read_timeout(Duration::from_secs(8))
                .build()
                .map_err(|_| "Не удалось создать клиент потока.".into())
        })
        .clone()?;
    let url = url.parse().map_err(|_| "Некорректный адрес потока.")?;
    runtime.block_on(async move {
        let http = tokio::time::timeout(Duration::from_secs(8), HttpStream::new(client, url))
            .await
            .map_err(|_| "Превышено время подключения к потоку.")?
            .map_err(|err| match err {
                HttpStreamError::ResponseFailure(e) => format!(
                    "Сервер аудио вернул ошибку {}.",
                    e.response().status().as_u16()
                ),
                HttpStreamError::FetchFailure(_) => {
                    "Не удалось подключиться к серверу аудио.".to_string()
                }
            })?;
        let seekable = http
            .header("accept-ranges")
            .is_some_and(|s| s.eq_ignore_ascii_case("bytes"));
        let stalled = Arc::new(AtomicBool::new(false));
        let progress = stalled.clone();
        let reader = StreamDownload::from_stream(
            http,
            BoundedStorageProvider::new(
                MemoryStorageProvider,
                NonZeroUsize::new(8 * 1024 * 1024).unwrap(),
            ),
            Settings::default()
                .prefetch_bytes(24 * 1024)
                .retry_timeout(Duration::from_secs(4))
                .on_progress(move |_, _, _| progress.store(false, Relaxed))
                .on_reconnect(move |_, cancel| {
                    if stalled.swap(true, Relaxed) {
                        cancel.cancel()
                    }
                }),
        )
        .await
        .map_err(|_| "Не удалось создать буфер потока.")?;
        let cancel = reader.cancellation_token();
        let decoder = tokio::task::spawn_blocking(move || {
            let len = reader.content_length();
            let mut builder = Decoder::builder().with_data(reader);
            if let Some(size) = len {
                builder = builder.with_byte_len(size).with_seekable(seekable);
            }
            builder.build().map(|d| Box::new(d) as Audio)
        });
        tokio::time::timeout(Duration::from_secs(10), decoder)
            .await
            .map_err(|_| {
                cancel.cancel();
                "Сервер аудио не прислал данные вовремя."
            })?
            .map_err(|_| "Не удалось запустить декодер.")?
            .map_err(|_| "Формат потока не поддерживается.".into())
    })
}
struct MarkStart {
    source: Audio,
    first: Option<(u64, Arc<AtomicU64>)>,
}
impl Iterator for MarkStart {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let sample = self.source.next()?;
        if let Some((id, marker)) = self.first.take() {
            marker.store(id, Relaxed)
        }
        Some(sample)
    }
}
impl Source for MarkStart {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.source.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.source.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
    fn try_seek(&mut self, t: Duration) -> std::result::Result<(), SeekError> {
        self.source.try_seek(t)
    }
}
struct SampleFrame {
    samples: [f32; 2],
    rate: u32,
    generation: u64,
}
struct PcmTap<S> {
    inner: S,
    tx: rtrb::Producer<SampleFrame>,
    generation: Arc<AtomicU64>,
    enabled: Arc<AtomicBool>,
    channel: u16,
    left: f32,
}
impl<S: Source> Iterator for PcmTap<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let s = self.inner.next()?;
        let channels = self.inner.channels().get();
        if self.channel == 0 {
            self.left = s
        }
        self.channel += 1;
        if self.channel >= channels {
            self.channel = 0;
            if self.enabled.load(Relaxed) {
                let _ = self.tx.push(SampleFrame {
                    samples: [self.left, s],
                    rate: self.inner.sample_rate().get(),
                    generation: self.generation.load(Relaxed),
                });
            }
        }
        Some(s)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}
impl<S: Source> Source for PcmTap<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, t: Duration) -> std::result::Result<(), SeekError> {
        self.inner.try_seek(t)
    }
}
const N: usize = 2048;
struct Analyzer {
    fft: Arc<dyn rustfft::Fft<f32>>,
    scratch: Vec<Complex32>,
    buf: Vec<Complex32>,
    samples: Vec<[f32; 2]>,
    window: Vec<f32>,
    power: Vec<f32>,
    levels: [f32; 32],
}
impl Analyzer {
    fn new() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(N);
        Self {
            scratch: vec![Complex32::default(); fft.get_inplace_scratch_len()],
            fft,
            buf: vec![Complex32::default(); N],
            samples: Vec::with_capacity(N),
            window: (0..N)
                .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos())
                .collect(),
            power: vec![0.; N / 2 + 1],
            levels: [0.; 32],
        }
    }
    fn push(&mut self, s: [f32; 2], rate: f32) -> bool {
        self.samples.push(s);
        if self.samples.len() < N {
            return false;
        }
        self.power.fill(0.);
        for ch in 0..2 {
            for i in 0..N {
                self.buf[i] = Complex32::new(self.samples[i][ch] * self.window[i], 0.)
            }
            self.fft
                .process_with_scratch(&mut self.buf, &mut self.scratch);
            for (p, x) in self.power.iter_mut().zip(&self.buf) {
                *p += x.norm_sqr() * 8.0 / (N * N) as f32
            }
        }
        let edge = |i: usize| {
            40. * ((rate * 0.5).min(16000.) / 40.).powf(i as f32 / 32.) * N as f32 / rate
        };
        for (i, l) in self.levels.iter_mut().enumerate() {
            let (lo, hi) = (edge(i), edge(i + 1));
            let k = ((lo + hi) * 0.5).min((N / 2 - 1) as f32);
            let pow = if hi - lo < 1. {
                let b = k as usize;
                self.power[b] * (1. - k.fract()) + self.power[b + 1] * k.fract()
            } else {
                let bins = &self.power
                    [(lo.ceil() as usize).min(N / 2)..(hi.ceil() as usize).min(N / 2 + 1)];
                bins.iter().sum::<f32>() / bins.len().max(1) as f32
            };
            let target = (1. + pow.max(1e-10).log10() / 7.).clamp(0., 1.);
            let tau = if target > *l { 0.035 } else { 0.2 };
            *l += (target - *l) * (1. - (-512. / rate / tau).exp());
        }
        self.samples.copy_within(512.., 0);
        self.samples.truncate(N - 512);
        true
    }
}
enum Control {
    Start(u64, Audio, f32),
    Toggle,
    Volume(f32),
    Seek(u64, f32),
    Stop,
}
pub struct Player {
    commands: mpsc::Sender<Control>,
    pub enabled: Arc<AtomicBool>,
    pub active: bool,
    pub pos: f32,
    pub levels: [f32; 32],
}
impl Player {
    pub fn new(bus: Bus) -> Self {
        let (commands, rx) = mpsc::channel();
        let enabled = Arc::new(AtomicBool::new(false));
        let capture = enabled.clone();
        let enabled_fft = enabled.clone();
        let (tx, mut pcm) = rtrb::RingBuffer::<SampleFrame>::new(16384);
        let gen_id = Arc::new(AtomicU64::default());
        let next_gen = gen_id.clone();
        let (spectrum, values) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut analyzer = Analyzer::new();
            let mut format = (0, 0);
            let mut instant = std::time::Instant::now();
            while !pcm.is_abandoned() {
                while let Ok(f) = pcm.pop() {
                    if format != (f.rate, f.generation) {
                        analyzer.samples.clear();
                        analyzer.levels.fill(0.);
                        format = (f.rate, f.generation)
                    }
                    if analyzer.push(f.samples, f.rate as f32)
                        && instant.elapsed() >= Duration::from_millis(34)
                    {
                        let _ = spectrum.try_send((f.generation, analyzer.levels));
                        instant = std::time::Instant::now();
                    }
                }
                std::thread::sleep(Duration::from_millis(if enabled_fft.load(Relaxed) {
                    8
                } else {
                    80
                }));
            }
        });
        std::thread::spawn(move || {
            let (player, output) = rodio::Player::new();
            let tap = PcmTap {
                inner: output,
                tx,
                generation: gen_id,
                enabled: capture.clone(),
                channel: 0,
                left: 0.,
            };
            let error = bus.clone();
            let sink = rodio::DeviceSinkBuilder::from_default_device().and_then(|b| {
                b.with_error_callback(move |_| error.send(Msg::AudioError))
                    .open_sink_or_fallback()
            });
            let Ok(mut device) = sink else {
                bus.send(Msg::AudioError);
                return;
            };
            device.log_on_drop(false);
            device.mixer().add(tap);
            let first = Arc::new(AtomicU64::default());
            let mut starting = None;
            let mut playing = None;
            let mut levels = [0.; 32];
            loop {
                let command = if playing.is_none() || player.is_paused() {
                    rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                } else if starting.is_some() {
                    rx.recv_timeout(Duration::from_millis(5))
                } else {
                    rx.recv_timeout(Duration::from_millis(if capture.load(Relaxed) {
                        34
                    } else {
                        200
                    }))
                };
                match command {
                    Ok(Control::Start(id, source, volume)) => {
                        // append() already drains stopped sources. clear() also waits
                        // and sets a skip count that can race the previous track's EOF.
                        if playing.is_some() {
                            player.stop();
                        }
                        player.set_volume(volume);
                        let duration = source
                            .total_duration()
                            .map(|v| v.as_secs_f32())
                            .unwrap_or_default();
                        next_gen.fetch_add(1, Relaxed);
                        levels.fill(0.);
                        starting = Some(duration);
                        player.append(MarkStart {
                            source,
                            first: Some((id, first.clone())),
                        });
                        player.play();
                        playing = Some(id);
                    }
                    Ok(Control::Stop) => {
                        player.stop();
                        starting = None;
                        playing = None;
                    }
                    Ok(Control::Toggle) => {
                        if player.is_paused() {
                            player.play()
                        } else {
                            player.pause()
                        }
                    }
                    Ok(Control::Volume(v)) => player.set_volume(v),
                    Ok(Control::Seek(id, v)) if playing == Some(id) => {
                        if player.try_seek(Duration::from_secs_f32(v)).is_err() {
                            bus.send(Msg::SeekError(id))
                        }
                        next_gen.fetch_add(1, Relaxed);
                        levels.fill(0.);
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    _ => (),
                }
                if let Some(id) = playing {
                    if let Some(duration) = starting {
                        if first.load(Relaxed) != id && !player.empty() {
                            continue;
                        }
                        bus.send(Msg::Started(id, duration));
                        starting = None;
                    }
                    if player.empty() {
                        playing = None;
                        bus.send(Msg::Ended(id));
                        continue;
                    }
                    let active = !player.is_paused();
                    if !active {
                        levels.fill(0.)
                    }
                    if let Ok((generation, data)) = values.try_recv()
                        && active
                        && generation == next_gen.load(Relaxed)
                    {
                        levels = data
                    }
                    bus.send(Msg::Position(
                        id,
                        player.get_pos().as_secs_f32(),
                        active,
                        levels,
                    ))
                }
            }
        });
        Self {
            commands,
            enabled,
            active: false,
            pos: 0.,
            levels: [0.; 32],
        }
    }
    pub fn start(&mut self, id: u64, audio: Audio, v: f32) {
        self.pos = 0.;
        self.levels.fill(0.);
        let _ = self.commands.send(Control::Start(id, audio, v));
    }
    pub fn stop(&mut self) {
        self.active = false;
        self.levels.fill(0.);
        let _ = self.commands.send(Control::Stop);
    }
    pub fn toggle(&self) {
        let _ = self.commands.send(Control::Toggle);
    }
    pub fn volume(&self, v: f32) {
        let _ = self.commands.send(Control::Volume(v));
    }
    pub fn seek(&self, id: u64, v: f32) {
        let _ = self.commands.send(Control::Seek(id, v));
    }
}

#[cfg(test)]
pub(crate) fn silent_wav(channels: u16) -> Vec<u8> {
    let size = 48000 * u32::from(channels) * 2 * 2;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(channels.to_le_bytes());
    wav.extend(48000u32.to_le_bytes());
    wav.extend((size / 2).to_le_bytes());
    wav.extend((2 * channels).to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    wav.resize(44 + size as usize, 0u8);
    wav
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starts_http_before_full_download() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/silence.wav", listener.local_addr().unwrap());
        let (ready, rx) = mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut client, _) = listener.accept().unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = [0; 2048];
            let mut n = 0;
            while !request[..n].ends_with(b"\r\n\r\n") {
                let count = client.read(&mut request[n..]).unwrap();
                assert!(count > 0);
                n += count;
            }
            let wav = silent_wav(2);
            write!(client,"HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",wav.len()).unwrap();
            // Hold the rest until the first sample. The old 256 KiB prefetch
            // could never satisfy this handshake.
            client.write_all(&wav[..96 * 1024]).unwrap();
            rx.recv_timeout(Duration::from_secs(3))
                .expect("decoder waited for the rest of the track");
            client.write_all(&wav[96 * 1024..]).unwrap();
        });
        let mut audio = stream(url).unwrap();
        assert_eq!(audio.channels().get(), 2);
        assert_eq!(audio.next(), Some(0.));
        ready.send(()).unwrap();
        assert_eq!(audio.count(), 48000 * 2 * 2 - 1);
        server.join().unwrap();
    }

    #[test]
    fn stop_then_restart_while_paused() {
        let (player, mut output) = rodio::Player::new();
        let marker = Arc::new(AtomicU64::default());
        let start = |id| {
            player.append(MarkStart {
                source: Box::new(Decoder::try_from(std::io::Cursor::new(silent_wav(2))).unwrap()),
                first: Some((id, marker.clone())),
            });
            player.play();
        };
        start(1);
        output.by_ref().take(4096).for_each(drop);
        assert_eq!(marker.load(Relaxed), 1);
        player.pause();
        output.by_ref().take(4096).for_each(drop);
        player.stop();
        output.by_ref().take(4096).for_each(drop);
        assert!(player.empty());
        start(2);
        output.by_ref().take(4096).for_each(drop);
        assert_eq!(marker.load(Relaxed), 2);
    }
    #[test]
    fn missing_file() {
        assert!(file(Path::new("not-a-real-nocturne-test-file.wav")).is_err())
    }
    #[test]
    #[ignore = "uses Windows audio output, silence only"]
    fn device() {
        let (tx, rx) = mpsc::channel();
        let mut p = Player::new(Bus(tx, Default::default(), Default::default()));
        for channels in 1..=2 {
            p.enabled.store(channels == 2, Relaxed);
            let id = channels as u64;
            let wav = silent_wav(channels);
            let path = std::env::temp_dir()
                .join(format!("polaris-silence-{}-{id}.wav", std::process::id()));
            std::fs::write(&path, wav).unwrap();
            let source = file(&path).unwrap();
            std::fs::remove_file(path).unwrap();
            let start = std::time::Instant::now();
            p.start(id, source, 0.15);
            let mut paused = false;
            let mut pos = false;
            let mut ended = false;
            for _ in 0..120 {
                match rx.recv_timeout(Duration::from_secs(3)).unwrap() {
                    Msg::AudioError => panic!("device error"),
                    Msg::Started(_, _) => {
                        println!("first sample reported after {:?}", start.elapsed())
                    }
                    Msg::SeekError(_) => panic!("seek error"),
                    Msg::Position(n, t, active, levels) if n == id => {
                        assert_eq!(levels, [0.; 32]);
                        if !pos && t > 0.0 {
                            println!(
                                "channels={channels}, first non-zero position after {:?} since start command",
                                start.elapsed()
                            );
                            pos = true;
                            p.toggle()
                        } else if !active && !paused {
                            paused = true;
                            p.seek(id, 1.4);
                            p.volume(0.1);
                            p.toggle()
                        }
                    }
                    Msg::Ended(n) if n == id => {
                        ended = true;
                        break;
                    }
                    _ => (),
                }
            }
            assert!(pos && paused && ended);
        }
    }
    #[test]
    fn silence_and_antiphase() {
        let mut a = Analyzer::new();
        for _ in 0..4096 {
            a.push([0., 0.], 48000.);
        }
        assert_eq!(a.levels, [0.; 32]);
        for i in 0..8192 {
            let x = (i as f32 * 0.14).sin();
            a.push([x, -x], 48000.);
        }
        assert!(a.levels.iter().any(|v| *v > 0.65))
    }
}
