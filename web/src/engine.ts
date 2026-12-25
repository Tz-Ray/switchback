import Lab from './worker.ts?worker&inline';

/** Centre, radius, 1 for a curve to the left, and the length of the spirals */
export type Curve = [number, number, number, number, number];

/** A road that still changes: east, north and height of each station, and what it costs */
export interface Line {
    line: number[];
    length: number;
    cost: number;
    total: number;
    over: number;
    count: number;
}

export interface Finding {
    what: string;
    clause: string;
    must: boolean;
    kept: boolean;
    asked: string;
    found: string;
    station: number | null;
}

export interface Finished {
    what: 'finished';
    broken: number;
    report: {
        speed: number;
        from: [number, number];
        to: [number, number];
        curves: { radius: number; left: boolean }[];
        grades: { vertices: [number, number][] };
        length: number;
        cost: { paving: number; earthworks: number; total: number };
        volumes: { cut: number; fill: number; brought: number; taken: number; carried: number };
        overtaking: number;
        earth: { step: number; cut: number[]; fill: number[]; onward: number[]; outside: number[] };
        /** `above`: by which share the earthworks are dearer than the bound, where that says anything */
        proof: { bound: number; above: number | null };
        findings: Finding[];
    };
    /** Five places for each station, from the left to the right: slope, edge, middle, edge, slope */
    across: number[];
    /** Direction, curvature and banking of each station */
    banks: [number, number, number][];
    heights: number[];
    ground: number[];
    step: number;
    xml: string;
}

export interface Today {
    what: 'today';
    total: number;
    length: number;
    sharpest: number;
    over: number;
    line: number[];
}

export type News =
    | (Line & { what: 'found'; curves: Curve[]; looked: number })
    | (Line & { what: 'better' | 'stricter' })
    | Finished
    | Today
    | { what: 'given up' | 'error'; why: string }
    | { what: 'done' };

export interface Question {
    from: [number, number];
    to: [number, number];
    speed: number;
    way?: number;
    lines?: number;
    curves?: Curve[];
    date?: string;
}

/** One worker that knows the map */
export class Crew {
    private readonly worker = new Lab();
    constructor(module: WebAssembly.Module, about: Uint8Array, heights: Uint8Array) {
        this.worker.postMessage({ module, about, heights });
    }

    ask(question: Question, tell: (news: News) => void): Promise<void> {
        return new Promise((resolve, reject) => {
            this.worker.onerror = (e) => reject(new Error(e.message || 'the engine stopped'));
            this.worker.onmessage = ({ data }: MessageEvent<News>) => {
                if (data.what === 'done') resolve();
                else tell(data);
            };
            this.worker.postMessage({ question: JSON.stringify(question) });
        });
    }

    stop(): void {
        this.worker.terminate();
    }
}
