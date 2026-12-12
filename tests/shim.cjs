const assert = require('node:assert/strict');
const vm = require('node:vm');
const source = require('node:fs').readFileSync('src/shim.js', 'utf8');
const storage = new Map([['npoid.token','untouched'],['Govolte_queue','x'.repeat(50001)]]);
let reloads = 0;
const original = function (...args) { return [this,...args]; };
const window = {fetch:original};
const context = {
  window, Blob,
  location:{origin:'https://smarttv.npoplayer.nl', reload(){reloads++;}},
  localStorage:{getItem:k=>storage.get(k), removeItem:k=>storage.delete(k)}
};
const run = action => vm.runInNewContext(source + '(' + JSON.stringify(action) + ')',context);
(async () => {
  assert.equal(run('patch'),'reloaded');
  assert.equal(reloads,1);
  assert.equal(storage.has('Govolte_queue'),false);
  assert.equal(run('patch'),'patched');
  const wrapper = window.fetch;
  assert.equal(run('patch'),'patched');
  assert.equal(window.fetch,wrapper);
  for (const arg of ['https://topspin.npo.nl/web-event',{url:'https://atconnect.npo.nl/event'}]) {
    const response = await window.fetch(arg);
    assert.ok(response.ok && response.status === 204);
  }
  const url = 'https://other.invalid/?url=https://topspin.npo.nl/';
  assert.deepEqual(window.fetch(url,5),[window,url,5]);
  storage.set('Govolte_queue','[1,2]');
  assert.equal(run('status').count,2);
  assert.equal(run('clear'),'cleared');
  assert.equal(run('status').bytes,0);
  assert.equal(run('restore'),'restored');
  assert.equal(window.fetch,original);
  assert.equal(storage.get('npoid.token'),'untouched');
})();
