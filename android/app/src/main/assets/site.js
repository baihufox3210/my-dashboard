// Runs inside the pages of the site and tells the app what it cannot see from outside.
(() => {
  const app = window.BaihuApp;
  if (!app || window.baihuApp) return;
  window.baihuApp = true;

  let colour = '';
  const look = () => {
    const metas = [...document.querySelectorAll('meta[name=theme-color]')];
    const now = metas.find(meta => !meta.media || matchMedia(meta.media).matches)?.content || '';
    if (now && now !== colour) app.colour(colour = now);
  };
  new MutationObserver(look).observe(document.documentElement, {
    subtree: true, childList: true, attributes: true, attributeFilter: ['content', 'media'],
  });
  look();

  // The song is the only sound that starts over by itself.
  const songs = new WeakSet();
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () {
    if (this.loop && this instanceof HTMLAudioElement && !songs.has(this)) {
      songs.add(this);
      const tell = () => app.song(
        !this.paused,
        document.querySelector('.controls .name')?.textContent.trim() || '',
        this.currentTime * 1000,
        Number.isFinite(this.duration) ? this.duration * 1000 : -1,
        !!document.querySelector('.controls [data-do=next]'),
      );
      for (const kind of ['play', 'pause', 'seeked', 'durationchange']) this.addEventListener(kind, () => setTimeout(tell));
      window.baihuSeek = at => { this.currentTime = at / 1000; };
    }
    return play.call(this);
  };
})();
