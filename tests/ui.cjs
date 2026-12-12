const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const elements = {}, commands = [];
let bridge;
const ctx = {
  location:{pathname:'/media/developer/apps/usr/palm/applications/dev.homebrew.npofix/index.html'},
  document:{getElementById(id){return elements[id] ||= {focus(){}}},addEventListener(){}},
  setTimeout(){}, clearTimeout(){},
  PalmServiceBridge:function(){
    bridge = this;
    this.call = (_,payload) => commands.push(JSON.parse(payload).command.split(' ').pop());
  }
};
const reply = (stdoutString,returnValue=true) =>
  bridge.onservicecallback(JSON.stringify({returnValue,stdoutString}));
vm.runInNewContext(fs.readFileSync('app/app.js','utf8'),ctx);
reply('enabled\nrunning\ninvalid',false);
assert.equal(elements.toggle.textContent,'Disable fix');
assert.equal(elements.page.textContent,'Inspector offline');
elements.toggle.onclick();
elements.toggle.onclick();
reply('');
elements.toggle.onclick();
reply('disabled\nstopped\n{"inspector":false}');
assert.deepEqual(commands,['status','disable','status']);
elements.toggle.onclick();
reply('');
reply('enabled\nrunning\n{"open":true,"patched":true,"count":null,"bytes":102400}');
assert.equal(elements.queue.textContent,'100.0 KB');
assert.equal(elements.page.textContent,'Patched');
assert.equal(elements.toggle.textContent,'Disable fix');
