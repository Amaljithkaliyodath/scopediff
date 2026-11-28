import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import * as path from 'node:path';
import { relativeInside, parseJson, invoke } from '../runner';

test('validates workspace boundaries', () => {
  const root = path.resolve('workspace');
  assert.equal(relativeInside(root, path.join(root, 'a.txt')), 'a.txt');
  assert.throws(() => relativeInside(root, path.resolve(root, '..', 'outside')));
});
test('parses JSON and rejects invalid responses', () => {
  assert.deepEqual(parseJson('{"verification":"passed"}'), { verification: 'passed' });
  assert.throws(() => parseJson('invalid'));
});
test('invokes structured arguments and preserves exit code 3', async () => {
  const result = await invoke(process.execPath, process.cwd(), ['-e', 'process.stdout.write(JSON.stringify(process.argv.slice(1))); process.exit(3)', 'a b']);
  assert.equal(result.code, 3);
  assert.deepEqual(JSON.parse(result.stdout), ['a b']);
});
