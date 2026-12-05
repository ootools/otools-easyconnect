import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import * as Vue from 'vue';
import {parse, compileScript} from 'vue/compiler-sfc';
import ts from 'typescript';
import {profile} from './store-fixture.mjs';

// Exercise the real setup/save handlers without needing a browser or mocking Vue reactivity.
function component() {
  const source = fs.readFileSync(new URL('../src/components/ProfileForm.vue', import.meta.url), 'utf8');
  const {descriptor} = parse(source);
  const script = compileScript(descriptor, {id: 'profile-form-test'});
  const code = ts.transpileModule(script.content, {
    compilerOptions: {module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022},
  }).outputText;
  const module = {exports: {}};
  const requireVue = name => { assert.equal(name, 'vue'); return Vue; };
  new Function('require', 'module', 'exports', code)(requireVue, module, module.exports);
  return module.exports.default;
}

test('reactive profile edits emit a plain configuration and a separate password', () => {
  const scope = Vue.effectScope();
  try {
    const original = Vue.reactive(profile());
    const events = [];
    const state = scope.run(() => component().setup(
      {profile: original}, {expose() {}, emit: (...args) => events.push(args)},
    ));
    state.form.name = 'Renamed';
    state.password.value = 'private-input';
    state.save();
    assert.equal(original.name, 'Office');
    assert.equal(events[0][0], 'save');
    assert.equal(events[0][1].name, 'Renamed');
    assert.equal(events[0][2], 'private-input');
    assert.equal(JSON.stringify(events[0][1]).includes('private-input'), false);
  } finally {
    scope.stop();
  }
});
