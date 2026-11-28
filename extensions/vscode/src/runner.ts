import { execFile } from 'node:child_process';
import * as path from 'node:path';

export function relativeInside(root: string, selected: string): string {
  const value = path.relative(root, selected);
  if (!value || value === '..' || value.startsWith(`..${path.sep}`) || path.isAbsolute(value)) throw new Error('Select a file or directory inside the workspace.');
  return value;
}

export function invoke(executable: string, root: string, args: string[]): Promise<{ code: number; stdout: string; stderr: string }> {
  return new Promise((resolve, reject) => {
    execFile(executable, args, { cwd: root, timeout: 30000, maxBuffer: 8 * 1024 * 1024, windowsHide: true }, (error, stdout, stderr) => {
      if (error && typeof (error as NodeJS.ErrnoException).code !== 'number') return reject(new Error(`ScopeDiff could not run: ${error.message}`));
      resolve({ code: error ? (error as unknown as { code: number }).code : 0, stdout, stderr });
    });
  });
}

export function parseJson(value: string): unknown { return JSON.parse(value); }
