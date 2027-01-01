// Runs only at Zvuk's own top-level origin, including the return from Zvuk ID.
if (self === top && location.origin === 'https://zvuk.com') {
  addEventListener('load', async () => {
    const post = data => window.ipc.postMessage(JSON.stringify(data))
    const sleep = ms => new Promise(resolve => setTimeout(resolve, ms))
    // Load the small same-origin photo while the signed-in page is still open.
    // Native Rust decodes the image. Hidden WebViews may defer image.decode().
    async function profilePhoto(src) {
      if (!src) return
      const url = new URL(src.replace(/\{size\}|%7Bsize%7D/i, '300x300'), location.origin)
      if (url.origin !== location.origin || url.username || url.password ||
          !url.pathname.startsWith('/static/avatar/')) return
      const response = await fetch(url, { credentials: 'same-origin', signal: AbortSignal.timeout(4500) })
      if (!response.ok || !response.headers.get('content-type')?.startsWith('image/')) return
      if (Number(response.headers.get('content-length')) > 256 * 1024) return
      const blob = await response.blob()
      if (!blob.size || blob.size > 256 * 1024) return
      return new Promise((resolve, reject) => {
        const reader = new FileReader()
        reader.onload = () => resolve(reader.result.split(',')[1])
        reader.onerror = reject
        reader.readAsDataURL(blob)
      })
    }
    const interactive = INTERACTIVE
    const returning = interactive && sessionStorage.getItem('polaris:signing-in') === 'yes'
    let reason = 'profile'
    for (let i=0; i<35; i++) {
      try {
        const response = await fetch('/api/tiny/profile', { cache: 'no-store' })
        const { result } = await response.json()
        if (!result?.token) throw Error()
        // The API may omit the optional anonymous flag on an authenticated profile.
        const guest = [true, 1, 'true', '1'].includes(result.is_anonymous)
        if (!guest || !interactive) {
          sessionStorage.removeItem('polaris:signing-in')
          const profile = {}
          if (!guest) {
            const name = typeof result.name === 'string' ? result.name.trim() : ''
            if (!name.includes('@') && name.replace(/\D/g, '').length < 7) {
              profile.name = name.slice(0, 120)
            }
            // Only the account ID is needed to look up a missing profile photo.
            const id = String(result.id ?? '')
            if (/^[0-9]{1,24}$/.test(id)) profile.id = id
            const src = typeof result.image === 'string' ? result.image : result.image?.src
            if (typeof src === 'string' && src.length <= 2048) profile.avatar = src
            profile.thumbnail = await profilePhoto(profile.avatar).catch(() => undefined)
          }
          post({token:result.token, guest, agent:navigator.userAgent, profile})
          return
        }
        if (!returning) {
          const login = document.querySelector('button[class*="_authButton"]') ||
            [...document.querySelectorAll('button')].find(el => el.textContent.trim() === 'Войти')
          if (login && window.next?.router?.isReady !== false) {
            sessionStorage.setItem('polaris:signing-in', 'yes')
            login.click()
            return
          }
          reason = 'button'
        } else reason = 'guest'
      } catch { reason = 'profile' }
      await sleep(450)
    }
    sessionStorage.removeItem('polaris:signing-in')
    post({error:reason})
  }, {once:true})
}
