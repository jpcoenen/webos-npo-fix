(function (action) {
  if (location.origin !== 'https://smarttv.npoplayer.nl') return 'waiting';
  var key = 'Govolte_queue';
  var q = localStorage.getItem(key) || '';
  if (action === 'status') {
    var count = 0;
    if (q) {
      try { count = JSON.parse(q).length; } catch (_) { count = null; }
    }
    return {open:true, patched:!!window.__npoTopspinPatched,
            count:count, bytes:new Blob([q]).size};
  }
  if (action === 'restore') {
    if (window.__npoFixFetch && window.fetch === window.__npoFixFetch) {
      window.fetch = window.__npoFixOriginal;
      delete window.__npoFixOriginal;
      delete window.__npoFixFetch;
      delete window.__npoTopspinPatched;
    }
    return 'restored';
  }
  localStorage.removeItem(key);
  if (action === 'clear') return 'cleared';
  if (!window.__npoTopspinPatched) {
    if (q.length > 50000) {
      location.reload();
      return 'reloaded';
    }
    var original = window.fetch;
    if (!original) return 'waiting';
    window.__npoFixOriginal = original;
    window.fetch = window.__npoFixFetch = function (url) {
      var u = typeof url === 'string' ? url : (url && (url.url || url.href)) || '';
      if (/^(?:https?:)?\/\/(?:topspin|atconnect)\.npo\.nl\//i.test(u)) {
        return Promise.resolve({ok:true, status:204, statusText:'No Content'});
      }
      return original.apply(this, arguments);
    };
    window.__npoTopspinPatched = true;
  }
  return 'patched';
})
