/** The road seen from the side: ground and road, how it curves, and where the earth goes. Drawn on a canvas; the numbers are also in the table of
 * the page. */

import type { Finished } from './engine.ts';

export const CUT = '#c26a1f';
export const FILL = '#008a7a';
const INK = '#2c2a26';
const SOFT = '#6d675b';
const GRID = '#d9d4c5';
const PAPER = '#f7f5ee';

export interface Sides {
    stations: number[];
    ground: number[];
    road: number[];
}

const nice = (span: number, parts: number): number => {
    const rough = span / parts;
    const ten = 10 ** Math.floor(Math.log10(rough));
    return ten * ([1, 2, 5, 10].find((k) => k * ten >= rough) ?? 10);
};

export class Drawing {
    private readonly canvas: HTMLCanvasElement;
    private sides: Sides | undefined;
    private finished: Finished | undefined;
    /** The station under the pointer or under the car */
    private marked: number | undefined;
    onmark: (station: number | undefined) => void = () => {};

    constructor(canvas: HTMLCanvasElement) {
        this.canvas = canvas;
        const at = (e: PointerEvent): void => {
            const length = this.length();
            if (!length) return;
            const box = canvas.getBoundingClientRect();
            const s = ((e.clientX - box.left - this.left) / (box.width - this.left - this.right)) * length;
            this.mark(s >= 0 && s <= length ? s : undefined);
            this.onmark(this.marked);
        };
        canvas.addEventListener('pointermove', at);
        canvas.addEventListener('pointerdown', at);
        canvas.addEventListener('pointerleave', () => {
            this.mark(undefined);
            this.onmark(undefined);
        });
        canvas.addEventListener('keydown', (e) => {
            const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
            const length = this.length();
            if (!by || !length) return;
            e.preventDefault();
            this.mark(Math.min(Math.max((this.marked ?? 0) + by * (e.shiftKey ? 100 : 20), 0), length));
            this.onmark(this.marked);
        });
        new ResizeObserver(() => this.draw()).observe(canvas);
    }

    private readonly left = 46;
    private readonly right = 14;

    private length(): number {
        return this.sides?.stations.at(-1) ?? 0;
    }

    show(sides: Sides | undefined, finished?: Finished): void {
        this.sides = sides;
        this.finished = finished;
        this.marked = undefined;
        this.draw();
    }

    mark(station: number | undefined): void {
        this.marked = station;
        this.draw();
    }

    draw(): void {
        const { canvas, sides } = this;
        const scale = Math.min(window.devicePixelRatio || 1, 2);
        const [w, h] = [canvas.clientWidth, canvas.clientHeight];
        if (w < 40 || h < 40) return;
        [canvas.width, canvas.height] = [Math.round(w * scale), Math.round(h * scale)];
        const g = canvas.getContext('2d')!;
        g.scale(scale, scale);
        g.clearRect(0, 0, w, h);
        g.font = '11px system-ui, sans-serif';
        if (!sides || sides.stations.length < 2) return;
        const { stations, ground, road } = sides;
        const length = this.length();
        const strips = this.finished ? 56 : 0;
        const [x0, x1, y0, y1] = [this.left, w - this.right, 10, h - 20 - strips];
        const [low, high] = [Math.min(...ground, ...road), Math.max(...ground, ...road)];
        const pad = 0.06 * (high - low) + 1;
        const x = (s: number): number => x0 + ((x1 - x0) * s) / length;
        const y = (z: number): number => y1 - ((y1 - y0) * (z - low + pad)) / (high - low + 2 * pad);

        // Grid
        g.strokeStyle = GRID;
        g.fillStyle = SOFT;
        g.lineWidth = 1;
        g.textBaseline = 'middle';
        g.textAlign = 'right';
        const gap = nice(high - low + 2 * pad, Math.max(2, (y1 - y0) / 34));
        for (let z = Math.ceil((low - pad) / gap) * gap; z < high + pad; z += gap) {
            g.beginPath();
            g.moveTo(x0, Math.round(y(z)) + 0.5);
            g.lineTo(x1, Math.round(y(z)) + 0.5);
            g.stroke();
            g.fillText(`${z.toFixed(0)} m`, x0 - 6, y(z));
        }
        g.textAlign = 'center';
        g.textBaseline = 'alphabetic';
        const far = nice(length, Math.max(2, (x1 - x0) / 90));
        for (let s = 0; s <= length; s += far) g.fillText(s === 0 ? '0' : `${(s / 1000).toFixed(far < 1000 ? 1 : 0)} km`, x(s), h - 6);

        // Where the road lies below the ground it is a cut, elsewhere a fill.
        const between = (colour: string, take: (r: number, e: number) => number): void => {
            g.beginPath();
            stations.forEach((s, i) => g.lineTo(x(s), y(ground[i]!)));
            for (let i = stations.length - 1; i >= 0; i--) g.lineTo(x(stations[i]!), y(take(road[i]!, ground[i]!)));
            g.closePath();
            g.globalAlpha = 0.55;
            g.fillStyle = colour;
            g.fill();
            g.globalAlpha = 1;
        };
        between(CUT, Math.min);
        between(FILL, Math.max);
        const line = (heights: number[], colour: string, width: number): void => {
            g.beginPath();
            stations.forEach((s, i) => g.lineTo(x(s), y(heights[i]!)));
            g.strokeStyle = colour;
            g.lineWidth = width;
            g.lineJoin = 'round';
            g.stroke();
        };
        line(ground, SOFT, 1);
        line(road, INK, 2);
        if (this.finished) this.strips(g, this.finished, x, y1 + 8);
        if (this.marked !== undefined) this.cross(g, x, y, y0, h - 20, x0, x1);
    }

    /** Two narrow strips below: which way it curves, and how much earth passes each place in which direction */
    private strips(g: CanvasRenderingContext2D, f: Finished, x: (s: number) => number, top: number): void {
        const name = (text: string, at: number): void => {
            g.fillStyle = SOFT;
            g.textAlign = 'right';
            g.textBaseline = 'middle';
            g.fillText(text, this.left - 6, at);
        };
        const axis = (at: number): void => {
            g.strokeStyle = GRID;
            g.lineWidth = 1;
            g.beginPath();
            g.moveTo(this.left, at + 0.5);
            g.lineTo(x(this.length()), at + 0.5);
            g.stroke();
        };
        const area = (count: number, step: number, value: (i: number) => number, middle: number, size: number, colour: string): void => {
            axis(middle);
            g.beginPath();
            g.moveTo(x(0), middle);
            for (let i = 0; i < count; i++) g.lineTo(x(i * step), middle - value(i) * size);
            g.lineTo(x((count - 1) * step), middle);
            g.fillStyle = colour;
            g.fill();
        };
        const sharpest = Math.max(...f.banks.map((b) => Math.abs(b[1])), 1e-9);
        name('bends', top + 11);
        area(f.banks.length, f.step, (i) => f.banks[i]![1] / sharpest, top + 11, 10, INK);
        const { onward, step } = f.report.earth;
        const most = Math.max(...onward.map(Math.abs), 1);
        name('earth', top + 37);
        area(onward.length, step, (i) => onward[i]! / most, top + 37, 12, SOFT);
        // Arrows in the longest stretches
        g.fillStyle = PAPER;
        g.textAlign = 'center';
        g.font = '9px system-ui, sans-serif';
        let from = 0;
        for (let i = 1; i <= onward.length; i++) {
            if (i < onward.length && Math.sign(onward[i]!) === Math.sign(onward[from]!)) continue;
            const wide = x((i - 1) * step) - x(from * step);
            let best = from;
            for (let k = from; k < i; k++) if (Math.abs(onward[k]!) > Math.abs(onward[best]!)) best = k;
            const size = (12 * Math.abs(onward[best]!)) / most;
            if (wide > 26 && size > 7) g.fillText(onward[best]! > 0 ? '▶' : '◀', x(best * step), top + 38 - (Math.sign(onward[best]!) * size) / 2);
            from = i;
        }
        g.font = '11px system-ui, sans-serif';
    }

    /** What is at the marked station */
    at(station: number): { ground: number; road: number; grade: number } | undefined {
        const s = this.sides;
        if (!s) return undefined;
        const i = Math.min(Math.max(s.stations.findIndex((v) => v >= station), 1), s.stations.length - 1);
        const [a, b] = [s.stations[i - 1]!, s.stations[i]!];
        const part = (station - a) / (b - a || 1);
        const of = (v: number[]): number => v[i - 1]! + (v[i]! - v[i - 1]!) * part;
        return { ground: of(s.ground), road: of(s.road), grade: (s.road[i]! - s.road[i - 1]!) / (b - a || 1) };
    }

    private cross(g: CanvasRenderingContext2D, x: (s: number) => number, y: (z: number) => number, top: number, bottom: number, x0: number, x1: number): void {
        const s = this.marked!;
        const here = this.at(s);
        if (!here) return;
        g.strokeStyle = INK;
        g.lineWidth = 1;
        g.beginPath();
        g.moveTo(Math.round(x(s)) + 0.5, top);
        g.lineTo(Math.round(x(s)) + 0.5, bottom);
        g.stroke();
        g.beginPath();
        g.arc(x(s), y(here.road), 4.5, 0, 7);
        g.fillStyle = INK;
        g.fill();
        g.strokeStyle = PAPER;
        g.lineWidth = 2;
        g.stroke();
        const deep = here.ground - here.road;
        const lines = [
            `${(s / 1000).toFixed(2)} km, ${here.road.toFixed(0)} m high`,
            `${Math.abs(100 * here.grade).toFixed(1)} % ${here.grade >= 0 ? 'up' : 'down'}`,
            `${Math.abs(deep).toFixed(1)} m ${deep >= 0 ? 'below' : 'above'} the ground`,
        ];
        const wide = Math.max(...lines.map((l) => g.measureText(l).width)) + 16;
        const left = Math.min(Math.max(x(s) + (x(s) + wide + 12 < x1 ? 10 : -wide - 10), x0), x1 - wide);
        g.fillStyle = 'rgb(247 245 238 / 94%)';
        g.strokeStyle = GRID;
        g.lineWidth = 1;
        g.beginPath();
        g.roundRect(left, top + 2, wide, 52, 4);
        g.fill();
        g.stroke();
        g.fillStyle = INK;
        g.textAlign = 'left';
        g.textBaseline = 'middle';
        lines.forEach((l, i) => g.fillText(l, left + 8, top + 13 + 15 * i));
    }
}
