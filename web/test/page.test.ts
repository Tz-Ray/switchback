/** Opens the built page in Chrome, from disk, and uses it. */

import assert from 'node:assert/strict';
import { spawn, type ChildProcess } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test, type TestContext } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';

const PAGE = new URL('../dist/index.html', import.meta.url);
const CHROME = [process.env['CHROME'], '/usr/bin/google-chrome', '/usr/bin/chromium'].find((path) => path && existsSync(path));
const ready = CHROME && existsSync(PAGE);
// Where every change is checked, nothing may be left out quietly.
const skip = ready || process.env['CI'] ? false : 'needs the built page, and Chrome (CHROME=/path/to/chrome)';

const profile = mkdtempSync(join(tmpdir(), 'switchback-'));
let chrome: ChildProcess | undefined;
let address = '';

before(async () => {
    if (skip) return;
    assert.ok(ready, 'no Chrome, or the page was not built');
    const flags = ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--no-sandbox'];
    chrome = spawn(CHROME!, [...flags, '--enable-unsafe-swiftshader', '--use-angle=swiftshader', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
    address = await new Promise((resolve, reject) => {
        let text = '';
        chrome!.on('exit', () => reject(new Error(text)));
        chrome!.stderr!.on('data', (data) => {
            text += data;
            const found = /ws:\/\/([^/]+)\//.exec(text);
            if (found) resolve(`http://${found[1]}`);
        });
    });
});

after(async () => {
    if (chrome) {
        // Not only `exit`: its other processes still write into the profile for a moment, and `close` comes when they are gone, too.
        const gone = new Promise((resolve) => chrome!.on('close', resolve));
        chrome.kill();
        await gone;
    }
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
});

/** Opens the page, runs a script before those of the page, and gives a way to run more */
async function open(t: TestContext, first = ''): Promise<{ run: <T>(script: string) => Promise<T>; until: (script: string) => Promise<void> }> {
    const { webSocketDebuggerUrl } = (await (await fetch(`${address}/json/new?about:blank`, { method: 'PUT' })).json()) as { webSocketDebuggerUrl: string };
    const socket = new WebSocket(webSocketDebuggerUrl);
    await new Promise((resolve) => (socket.onopen = resolve));
    const waiting = new Map<number, (answer: { result: { result?: { value: unknown }; exceptionDetails?: unknown } }) => void>();
    socket.onmessage = ({ data }) => {
        const answer = JSON.parse(String(data));
        waiting.get(answer.id)?.(answer);
    };
    const call = async (method: string, params: object): Promise<{ result?: { value: unknown }; exceptionDetails?: unknown }> => {
        const id = waiting.size + 1;
        const answer = new Promise<{ result: object }>((resolve) => waiting.set(id, resolve));
        socket.send(JSON.stringify({ id, method, params }));
        return (await answer).result;
    };
    const run = async <T>(expression: string): Promise<T> => {
        const { result, exceptionDetails } = await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
        assert.equal(exceptionDetails, undefined, JSON.stringify(exceptionDetails));
        return result!.value as T;
    };
    const until = async (script: string): Promise<void> => {
        const end = Date.now() + 240_000;
        while (!(await run<boolean>(`Boolean(${script})`))) {
            if (Date.now() > end) assert.fail(`waited in vain for ${script}; the page says "${await run(`$('status')?.textContent`)}"`);
            await sleep(100);
        }
    };
    t.after(() => {
        void call('Page.close', {});
        socket.close();
    });
    // Nothing here is about what the map looks like, and without a graphics card drawing takes long.
    const blind = `for (const name of ['drawElements', 'drawArrays', 'drawElementsInstanced', 'drawArraysInstanced']) WebGL2RenderingContext.prototype[name] = () => {};`;
    await call('Page.enable', {});
    await call('Page.addScriptToEvaluateOnNewDocument', { source: `${blind} window.$ = (id) => document.getElementById(id); ${first}` });
    await call('Page.navigate', { url: PAGE.href });
    await until(`document.readyState === 'complete'`);
    return { run, until };
}

const finished = `!$('result').hidden && !$('go').disabled`;

test('looks for a road when it was opened from disk', { skip }, async (t) => {
    // One search for a road of a kilometre or two is enough: B goes 600 m to the west and 1700 m to the south.
    const { run, until } = await open(t, `Object.defineProperty(navigator, 'hardwareConcurrency', { value: 2 });`);
    await until(finished);
    const move = (key: string, times: number): string =>
        `for (let i = 0; i < ${times}; i++) $('to').dispatchEvent(new KeyboardEvent('keydown', { key: '${key}', shiftKey: true }));`;
    await run(move('ArrowLeft', 6) + move('ArrowDown', 17));
    await run(`$('go').click()`);
    await until(`$('status').classList.contains('bad') || /km, \\d+ curves/.test($('crews').textContent)`);
    assert.doesNotMatch(await run(`$('status').className`), /bad/, await run(`$('status').textContent`));
    await run(`$('stop').click()`);
    assert.equal(await run(`$('status').textContent`), 'Stopped.');
});

test('shows the place that was chosen last, even if another one takes longer to unpack', { skip }, async (t) => {
    const { run, until } = await open(t);
    await until(finished);
    const shown = `[$('speed').value, $('total').textContent].join()`;
    const first = await run(shown);
    const choose = (i: number): string => `$('site').selectedIndex = ${i}; $('site').dispatchEvent(new Event('change'));`;
    await run(choose(1) + choose(0));
    await sleep(3000);
    assert.equal(await run(shown), first);
    await run(choose(1));
    await until(`${finished} && ${shown} !== '${first}'`);
});

test('says how fast one can go on, also on the second drive', { skip }, async (t) => {
    const { run, until } = await open(t);
    await until(finished);
    const label = `$('faster').textContent`;
    await run(`$('drive').click()`);
    await until(`${label} === 'Faster'`);
    await run(`$('faster').click(); $('faster').click()`);
    await until(`${label} === 'Real speed'`);
    await run(`$('leave').click(); $('drive').click()`);
    await until(`${label} === 'Faster'`);
});

test('says why there is no map without WebGL 2', { skip }, async (t) => {
    const { run, until } = await open(t, `HTMLCanvasElement.prototype.getContext = () => null;`);
    await until(`$('status').classList.contains('bad')`);
    assert.match(await run(`$('status').textContent`), /WebGL 2/);
});
