(function (action) {
  if (location.origin !== 'https://smarttv.npoplayer.nl') return 'waiting';
  var key = 'Govolte_queue';
  var ownsFetch = !!window.__npoFixFetch && window.fetch === window.__npoFixFetch;
  var active = ownsFetch && !!window.__npoFixActive;
  if (action === 'restore') {
    // Wrappers installed later may still delegate to ours. Make that path inert.
    if (window.__npoFixActive) window.__npoFixActive.enabled = false;
    if (ownsFetch) window.fetch = window.__npoFixOriginal;
    delete window.__npoFixActive;
    delete window.__npoFixOriginal;
    delete window.__npoFixFetch;
    delete window.__npoTopspinPatched;
    delete window.__npoFixReloading;
    if (window.__npoFixStopTracking) window.__npoFixStopTracking();
    delete window.__npoFixStopTracking;
    delete window.__npoFixTrackerActive;
    return 'restored';
  }
  var q = localStorage.getItem(key) || '';
  if (action === 'status') {
    var count = 0;
    if (q.length > 50000) count = null;
    else if (q) {
      try { count = JSON.parse(q).length; } catch (_) { count = null; }
    }
    return {open:true, patched:active, trackerActive:!!window.__npoFixTrackerActive,
            count:count, bytes:new Blob([q]).size};
  }
  localStorage.removeItem(key);
  if (action === 'clear') return 'cleared';
  if (window.__npoFixReloading) return 'waiting';
  if (!active) {
    if (q.length > 50000 && action !== 'patch-noreload') {
      window.__npoFixReloading = true;
      try { location.reload(); } catch (_) { delete window.__npoFixReloading; return 'waiting'; }
      return 'reloaded';
    }
    // Upgrade the fetch wrapper and listener installed by v0.1.x in place.
    var original = ownsFetch ? window.__npoFixOriginal : window.fetch;
    if (typeof original !== 'function') return 'waiting';
    if (window.__npoFixActive) window.__npoFixActive.enabled = false;
    else if (window.__npoFixStopTracking) {
      window.__npoFixStopTracking();
      delete window.__npoFixStopTracking;
    }
    var state = {enabled:true};
    window.__npoFixActive = state;
    window.__npoFixOriginal = original;
    window.fetch = window.__npoFixFetch = function (url) {
      var u = typeof url === 'string' ? url : (url && (url.url || url.href)) || '';
      if (state.enabled && /^(?:https?:)?\/\/(?:topspin|atconnect)\.npo\.nl\//i.test(u)) {
        if (typeof Response === 'function') {
          return Promise.resolve(new Response(null, {status:204, statusText:'No Content'}));
        }
        return Promise.resolve({ok:true, status:204, statusText:'No Content'});
      }
      return original.apply(this, arguments);
    };
    if (window.fetch !== window.__npoFixFetch) return 'waiting';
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
      window.__npoFixTrackerActive = false;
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
          if (next === tracker && next.time === skipWaypoint) return;
          release();
          tracker = next;
          originalTime = next.time;
          next.time = skipWaypoint;
          window.__npoFixTrackerActive = next.time === skipWaypoint;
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
