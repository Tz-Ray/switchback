import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { deflateRawSync } from 'node:zlib';
import { defineConfig, type Plugin } from 'vite';
import { pack } from './src/pack.ts';

const hash = (text: string): string => `'sha256-${createHash('sha256').update(text).digest('base64')}'`;
const ROOT = new URL('../', import.meta.url);
const small = (bytes: Uint8Array): string => deflateRawSync(bytes, { level: 9 }).toString('base64');

/** Stops if THIRD-PARTY.txt does not name a package that the engine is built from, or one that Rust's own library has brought along. */
function named(engine: Uint8Array): Uint8Array {
    const text = readFileSync(new URL('web/THIRD-PARTY.txt', ROOT), 'utf8');
    const args = ['tree', '--locked', '-p', 'web', '--target', 'wasm32-unknown-unknown', '-e', 'normal,no-proc-macro', '--prefix', 'none', '-f', '{p}'];
    // Those of this project say in which folder they are.
    const built = execFileSync('cargo', args, { cwd: ROOT, encoding: 'utf8' }).matchAll(/^(\S+) v([^\s(]+)$/gm);
    const brought = Buffer.from(engine).toString('latin1').matchAll(/registry\/(?:src\/)?[^/]+\/([\w-]+)-\d+\.\d+\.\d+[^/]*\/src/g);
    const used = [...[...built].map((m) => `${m[1]} ${m[2]}`), ...[...brought].map((m) => m[1]!)];
    const missing = new Set(used.filter((name) => !new RegExp(`(^|, )${name}(,| |$)`, 'm').test(text)));
    if (used.length === 0 || missing.size > 0) throw new Error(`web/THIRD-PARTY.txt does not name ${[...missing].join(', ')}`);
    return engine;
}

/** `import engine from 'virtual:engine'` gives the compiled engine, and `virtual:sites` the maps. */
function data(): Plugin {
    const make: Record<string, () => string> = {
        'virtual:engine': () => JSON.stringify(small(named(readFileSync(new URL('target/wasm32-unknown-unknown/wasm/web.wasm', ROOT))))),
        'virtual:sites': () =>
            JSON.stringify(
                ['rattlesnake', 'spirit'].map((name) => {
                    const about = readFileSync(new URL(`sites/${name}.json`, ROOT));
                    const raw = readFileSync(new URL(`sites/${name}.bin`, ROOT));
                    const heights = new Uint16Array(raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.length));
                    const road = new URL(`results/${name}/page.json`, ROOT);
                    const { columns } = JSON.parse(about.toString()) as { columns: number };
                    return { about: small(about), heights: small(pack(heights, columns)), road: existsSync(road) ? small(readFileSync(road)) : '' };
                }),
            ),
    };
    return {
        name: 'data',
        resolveId: (id) => (id in make ? `\0${id}` : undefined),
        load: (id) => (id.startsWith('\0virtual:') ? `export default ${make[id.slice(1)]!()}` : undefined),
    };
}

/** Puts script and style into the page, which then needs no other file, and may not fetch any. */
function single(): Plugin {
    return {
        name: 'single-file',
        enforce: 'post',
        generateBundle(_, bundle) {
            const files = Object.values(bundle);
            const page = files.find((f) => f.fileName === 'index.html');
            const script = files.find((f) => f.type === 'chunk');
            const style = files.find((f) => f.fileName.endsWith('.css'));
            if (page?.type !== 'asset' || script?.type !== 'chunk' || style?.type !== 'asset') throw new Error('expected one page, one script and one style');
            const code = script.code.trim().replaceAll('</script', '<\\/script').replaceAll('<!--', '<\\!--');
            const css = String(style.source).trim();
            const policy = `default-src 'none'; script-src ${hash(code)} 'wasm-unsafe-eval'; worker-src blob: data:; style-src ${hash(css)}; base-uri 'none'; form-action 'none'`;
            page.source = String(page.source)
                .replace(/\s*<script type="module"[^>]*><\/script>/, '')
                .replace(/\s*<link rel="stylesheet"[^>]*>/, '')
                .replace('<meta name="viewport"', () => `<meta http-equiv="Content-Security-Policy" content="${policy}">\n<meta name="viewport"`)
                .replace('</head>', () => `<style>${css}</style>\n</head>`)
                .replace('</body>', () => `<script type="module">${code}</script>\n</body>`);
            for (const f of [script, style]) delete bundle[f.fileName];
        },
    };
}

export default defineConfig({
    worker: { format: 'iife' }, // A page that was opened from disk may not start modules.
    base: './',
    build: { target: 'es2023', modulePreload: false, assetsInlineLimit: 1e6 },
    plugins: [data(), single()],
});
