(function () {
  'use strict';
  function el(id) { return document.getElementById(id); }
  var dir = decodeURIComponent(location.pathname.replace(/\/[^/]*$/, ''));
  var toggle = el('toggle'), clear = el('clear'), enabled, bridge, timer, pending, changing;
  function note(text) { el('note').textContent = text; }
  function show(lines) {
    if (lines[0] !== 'enabled' && lines[0] !== 'disabled') throw Error();
    enabled = lines[0] === 'enabled';
    toggle.textContent = enabled ? 'Disable fix' : 'Enable fix';
    el('daemon').textContent = lines[1] === 'running' ? 'Running' : 'Stopped';
    var p;
    try { p = JSON.parse(lines[2]); } catch (_) { p = null; }
    if (!p || p.inspector === false) {
      el('page').textContent = 'Inspector offline';
      el('queue').textContent = 'Unavailable';
      return;
    }
    el('page').textContent = !p.open ? 'Closed' : p.busy ? 'Inspector busy' :
      p.patched ? 'Patched' : 'Unpatched';
    var count = typeof p.count === 'number' ? p.count + ' items / ' : '';
    el('queue').textContent = typeof p.bytes === 'number' ?
      count + (p.bytes / 1024).toFixed(1) + ' KB' : 'Unavailable';
    return p;
  }
  function run(action, message) {
    if (bridge) { if (action !== 'status') pending = action; return; }
    clearTimeout(timer);
    try {
      if (!/^\/[a-zA-Z0-9._/-]+\/dev\.homebrew\.npofix$/.test(dir)) throw Error();
      bridge = new PalmServiceBridge();
      var request = bridge;
      timer = setTimeout(function () {
        if (bridge !== request) return;
        bridge = null;
        pending = changing = null;
        note('Service timed out. Checking again...');
        timer = setTimeout(refresh, 2000);
      }, action === 'disable' ? 14000 : 6000);
      bridge.onservicecallback = function (raw) {
        if (bridge !== request) return;
        clearTimeout(timer);
        bridge = null;
        try {
          var reply = JSON.parse(raw);
          if (!reply.returnValue && (action !== 'status' || !reply.stdoutString)) throw Error();
          var out = reply.stdoutString || '';
          if (action !== 'status') {
            run('status', action === 'clear' ?
              (out.trim() === '"cleared"' ? 'Queue cleared.' : 'Open NPO Start and try again.') :
              action === 'enable' ? 'Fix enabled. Open NPO Start to apply it.' :
              out.trim() === 'stopping' ? 'Fix disabled. Service is stopping.' : 'Fix disabled.');
            return;
          }
          var page = show(out.split('\n'));
          if (!page) note('Inspector unavailable on port 9998. Service controls still work.');
          else if (!enabled && page.patched) note('Close NPO Start fully to remove the remaining patch.');
          else if (enabled && out.split('\n')[1] === 'stopped') note('Service stopped. Disable and enable again to restart.');
          else if (enabled && page.trackerActive) note('Playback analytics optimization active.');
          else note(message || (enabled ? 'Enabled · Starts with your TV' : 'Disabled · Select Enable fix to start.'));
        } catch (_) { note('Check Homebrew Channel root access and the TV inspector on port 9998.'); }
        if (!pending) changing = false;
        if (pending) { var next = pending; pending = null; run(next); }
        else timer = setTimeout(refresh, 4000);
      };
      bridge.call('luna://org.webosbrew.hbchannel.service/exec',
        JSON.stringify({command: dir + '/autostart.sh ' + action}));
    } catch (_) { changing = false; bridge = null; note('Requires Homebrew Channel on a rooted LG TV.'); }
  }
  function refresh() { if (!document.hidden) run('status'); }
  toggle.onclick = function () {
    if (changing) return;
    if (typeof enabled !== 'boolean') return refresh();
    changing = true;
    note(enabled ? 'Stopping…' : 'Starting…');
    run(enabled ? 'disable' : 'enable');
  };
  clear.onclick = function () { if (!changing) { changing = true; run('clear'); } };
  document.addEventListener('keydown', function (e) {
    if (e.keyCode === 461) window.close();
    else if (e.keyCode >= 37 && e.keyCode <= 40) {
      e.preventDefault();
      (e.keyCode >= 39 ? clear : toggle).focus();
    }
  });
  document.addEventListener('visibilitychange', refresh);
  toggle.focus();
  refresh();
})();
