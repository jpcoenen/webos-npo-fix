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
    if (window.__npoFixStopTracking) {
      window.__npoFixStopTracking();
      delete window.__npoFixStopTracking;
    }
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
  // The player creates a fresh tracker for each stream. Capture media events
  // before the player's timeupdate handler, including inside ShadyDOM.
  // Install independently of fetch so an already patched page can upgrade.
  if (!window.__npoFixStopTracking && typeof document !== 'undefined') {
    var native = window.ShadyDOM && window.ShadyDOM.nativeMethods;
    var add = (native && native.addEventListener) || document.addEventListener;
    var remove = (native && native.removeEventListener) || document.removeEventListener;
    var tracker, originalTime;
    function skipWaypoint() {}
    function release() {
      if (tracker && tracker.time === skipWaypoint) tracker.time = originalTime;
      tracker = originalTime = null;
    }
    function onMedia() {
      try {
        var stacks = document.getElementsByTagName('page-stack-display');
        for (var i = stacks.length - 1; i >= 0; i--) {
          var change = stacks[i]._pageChange;
          var player = change && change.page && change.page.player;
          var props = player && player.npoTagProps;
          var next = props && props.streamTracker;
          if (!next || typeof next.time !== 'function') continue;
          if (next === tracker) return;
          release();
          tracker = next;
          originalTime = next.time;
          next.time = skipWaypoint;
          return;
        }
      } catch (_) { /* Unknown player versions keep the fetch fallback. */ }
    }
    add.call(document, 'timeupdate', onMedia, true);
    window.__npoFixStopTracking = function () {
      remove.call(document, 'timeupdate', onMedia, true);
      release();
    };
    onMedia();
  }
  return 'patched';
})
