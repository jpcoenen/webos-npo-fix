(function () {
  'use strict';
  function el(id) { return document.getElementById(id); }
  var dir = decodeURIComponent(location.pathname.replace(/\/[^/]*$/, ''));
  var toggle = el('toggle'), clear = el('clear'), enabled, bridge, timer, pending;
  function note(text) { el('note').textContent = text; }
  function show(lines) {
    enabled = lines[0] === 'enabled';
    toggle.textContent = enabled ? 'Disable fix' : 'Enable fix';
    el('daemon').textContent = lines[1] === 'running' ? 'Running' : 'Stopped';
    var p = JSON.parse(lines[2]);
    el('page').textContent = !p.open ? 'Closed' : p.busy ? 'Inspector busy' :
      p.patched ? 'Patched' : 'Unpatched';
    el('queue').textContent = typeof p.count === 'number' ?
      p.count + ' items · ' + (p.bytes / 1024).toFixed(1) + ' KB' : '—';
  }
  function run(action, message) {
    if (bridge) { if (action !== 'status') pending = action; return; }
    clearTimeout(timer);
    try {
      if (!/^\/[a-zA-Z0-9._/-]+\/dev\.homebrew\.npofix$/.test(dir)) throw Error();
      bridge = new PalmServiceBridge();
      bridge.onservicecallback = function (raw) {
        bridge = null;
        try {
          var reply = JSON.parse(raw);
          if (!reply.returnValue) throw Error();
          var out = reply.stdoutString || '';
          if (action !== 'status') {
            run('status', action === 'clear' ?
              (out.trim() === '"cleared"' ? 'Queue cleared.' : 'Open NPO Start and try again.') :
              action === 'enable' ? 'Fix enabled. Open NPO Start to apply it.' : 'Fix disabled.');
            return;
          }
          show(out.split('\n'));
          note(message || (enabled ? 'Enabled · Starts with your TV' : 'Disabled · Select Enable fix to start.'));
        } catch (_) { note('Check Homebrew Channel root access and the TV inspector on port 9998.'); }
        if (pending) { var next = pending; pending = null; run(next); }
        else timer = setTimeout(refresh, 4000);
      };
      bridge.call('luna://org.webosbrew.hbchannel.service/exec',
        JSON.stringify({command: dir + '/autostart.sh ' + action}));
    } catch (_) { bridge = null; note('Requires Homebrew Channel on a rooted LG TV.'); }
  }
  function refresh() { if (!document.hidden) run('status'); }
  toggle.onclick = function () {
    if (typeof enabled !== 'boolean') return refresh();
    note(enabled ? 'Stopping…' : 'Starting…');
    run(enabled ? 'disable' : 'enable');
  };
  clear.onclick = function () { run('clear'); };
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
