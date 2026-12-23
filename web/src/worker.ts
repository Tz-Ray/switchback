/// <reference lib="webworker" />
/** Runs the engine. One question at a time; whatever the engine tells on the way goes straight to the page. */

interface Engine {
    memory: WebAssembly.Memory;
    room(length: number): number;
    map(about: number, aboutLength: number, heights: number, heightsLength: number): void;
    ask(question: number, length: number): void;
}

const page = self as unknown as DedicatedWorkerGlobalScope;
let engine: Engine | undefined;

function put(bytes: Uint8Array): number {
    const at = engine!.room(bytes.length);
    new Uint8Array(engine!.memory.buffer, at, bytes.length).set(bytes);
    return at;
}

page.onmessage = ({ data }: MessageEvent<{ module: WebAssembly.Module; about: Uint8Array; heights: Uint8Array } | { question: string }>) => {
    if ('module' in data) {
        const tell = (at: number, length: number): void => {
            page.postMessage(JSON.parse(new TextDecoder().decode(new Uint8Array(engine!.memory.buffer, at, length))));
        };
        engine = new WebAssembly.Instance(data.module, { page: { tell } }).exports as unknown as Engine;
        engine.map(put(data.about), data.about.length, put(data.heights), data.heights.length);
    } else {
        const question = new TextEncoder().encode(data.question);
        engine!.ask(put(question), question.length);
    }
};
