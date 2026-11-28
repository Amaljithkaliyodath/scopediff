import * as vscode from 'vscode';
import * as fs from 'node:fs/promises';
import { invoke, relativeInside, parseJson } from './runner';

type Session = { name: string; file_count: number; content_capture: boolean };
class Sessions implements vscode.TreeDataProvider<vscode.TreeItem> {
  private changed = new vscode.EventEmitter<void>();
  readonly onDidChangeTreeData = this.changed.event;
  refresh(): void { this.changed.fire(); }
  getTreeItem(item: vscode.TreeItem): vscode.TreeItem { return item; }
  async getChildren(): Promise<vscode.TreeItem[]> {
    if (!vscode.workspace.isTrusted) return [new vscode.TreeItem('Trust this workspace to use ScopeDiff')];
    try {
      const root = await workspace(); if (!root) return [];
      const result = await run(root, ['list', '--json']);
      return (parseJson(result.stdout) as Session[]).map(session => {
        const item = new vscode.TreeItem(session.name); item.description = `${session.file_count} files`;
        item.command = { command: 'scopediff.check', title: 'Check', arguments: [session.name] }; return item;
      });
    } catch (error) { return [new vscode.TreeItem(`ScopeDiff: ${String(error)}`)]; }
  }
}
async function workspace(): Promise<string | undefined> {
  if (!vscode.workspace.isTrusted) throw new Error('Workspace Trust is required to run ScopeDiff.');
  const folders = vscode.workspace.workspaceFolders ?? [];
  if (!folders.length) throw new Error('Open a local workspace folder first.');
  const selected = folders.length === 1 ? folders[0] : await vscode.window.showWorkspaceFolderPick();
  if (!selected) return undefined;
  if (selected.uri.scheme !== 'file') throw new Error('Only local workspaces are supported.');
  return fs.realpath(selected.uri.fsPath);
}
async function run(root: string, args: string[], allowViolation = false) {
  const executable = vscode.workspace.getConfiguration('scopediff').get<string>('executable', 'scopediff');
  const result = await invoke(executable, root, args);
  if (result.code !== 0 && !(allowViolation && result.code === 3)) throw new Error(result.stderr || `ScopeDiff exited with code ${result.code}`);
  return result;
}
async function chooseSession(root: string, input?: string): Promise<string | undefined> {
  if (input) return input;
  const sessions = parseJson((await run(root, ['list', '--json'])).stdout) as Session[];
  return vscode.window.showQuickPick(sessions.map(s => s.name), { placeHolder: 'Select a ScopeDiff session' });
}
function named(name: string): string[] { return name === 'default' ? [] : ['--name', name]; }
async function document(title: string, content: string): Promise<void> {
  const doc = await vscode.workspace.openTextDocument({ language: 'text', content: `${title}\n\n${content}` }); await vscode.window.showTextDocument(doc, { preview: true });
}
export function activate(context: vscode.ExtensionContext): void {
  const sessions = new Sessions();
  context.subscriptions.push(vscode.window.registerTreeDataProvider('scopediff.sessions', sessions));
  const command = (name: string, action: (...args: string[]) => Promise<void>) => context.subscriptions.push(vscode.commands.registerCommand(name, async (...args: string[]) => { try { await action(...args); } catch (error) { void vscode.window.showErrorMessage(`ScopeDiff: ${error instanceof Error ? error.message : String(error)}`); } }));
  command('scopediff.refresh', async () => sessions.refresh());
  command('scopediff.version', async () => { const root = await workspace(); if (root) void vscode.window.showInformationMessage((await run(root, ['--version'])).stdout.trim()); });
  command('scopediff.start', async () => {
    const root = await workspace(); if (!root) return;
    const name = await vscode.window.showInputBox({ prompt: 'Session name (leave empty for default)' }); if (name === undefined) return;
    const paths = await vscode.window.showOpenDialog({ canSelectMany: true, canSelectFiles: true, canSelectFolders: true, openLabel: 'Allow selected paths' }); if (!paths?.length) return;
    const args = ['start', ...named(name || 'default')];
    for (const item of paths) { if (item.scheme !== 'file') throw new Error('Only local files are supported.'); const resolved = await fs.realpath(item.fsPath); const relative = relativeInside(root, resolved); const stat = await fs.stat(resolved); args.push('--allow', stat.isDirectory() ? `${relative}/` : relative); }
    const capture = await vscode.window.showQuickPick(['Hash only', 'Capture text content'], { placeHolder: 'Capture mode (text snapshots may contain confidential code)' }); if (!capture) return; if (capture === 'Capture text content') args.push('--capture-content');
    const git = await vscode.window.showQuickPick(['No Git context', 'Include Git context']); if (!git) return; if (git === 'Include Git context') args.push('--git');
    await run(root, args); sessions.refresh(); void vscode.window.showInformationMessage('ScopeDiff baseline created.');
  });
  command('scopediff.check', async (name?: string) => {
    const root = await workspace(); if (!root) return; const session = await chooseSession(root, name); if (!session) return;
    const result = await run(root, ['check', ...named(session), '--diff', '--json'], true);
    const report = parseJson(result.stdout) as { verification: string; changes: Array<{ path: string; kind: string; in_scope: boolean; detail?: { unified_diff?: string; reason?: string } }> };
    const lines = report.changes.map(c => `${c.kind} ${c.in_scope ? 'in scope' : 'OUT OF SCOPE'} ${c.path}\n${c.detail?.unified_diff ?? c.detail?.reason ?? ''}`).join('\n');
    await document(`Verification: ${report.verification.toUpperCase()}`, lines || 'No changes.');
  });
  command('scopediff.history', async () => { const root = await workspace(); if (root) await document('ScopeDiff history', (await run(root, ['history', '--json'])).stdout); });
  command('scopediff.reset', async (name?: string) => { const root = await workspace(); if (!root) return; const session = await chooseSession(root, name); if (!session) return; if (await vscode.window.showWarningMessage(`Remove ScopeDiff baseline for ${session}?`, { modal: true }, 'Reset') !== 'Reset') return; await run(root, ['reset', ...named(session), '--yes']); sessions.refresh(); });
}
export function deactivate(): void {}
