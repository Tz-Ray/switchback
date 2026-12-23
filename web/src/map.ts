import { unpack } from './pack.ts';

export interface About {
    title: string;
    about: string;
    epsg: number;
    speed: number;
    icy: boolean;
    corner: [number, number];
    cell: number;
    columns: number;
    rows: number;
    lowest: number;
    unit: number;
    road: [number, number][];
}

export type Place = [number, number];

/** The ground, as in the engine */
export class GroundMap {
    readonly about: About;
    readonly heights: Uint16Array;
    constructor(about: About, packed: Uint8Array) {
        this.about = about;
        this.heights = unpack(packed, about.columns);
    }

    /** East, north and the height of the middle, from which everything is drawn */
    get middle(): [number, number, number] {
        const { corner, cell, columns, rows } = this.about;
        const [x, y] = [corner[0] + (cell * (columns - 1)) / 2, corner[1] + (cell * (rows - 1)) / 2];
        return [x, y, 0];
    }

    contains([x, y]: Place, inside = 0): boolean {
        const { corner, cell, columns, rows } = this.about;
        const [a, b] = [x - corner[0], y - corner[1]];
        return a >= inside && b >= inside && a <= cell * (columns - 1) - inside && b <= cell * (rows - 1) - inside;
    }

    height([x, y]: Place): number {
        const { corner, cell, columns, rows, lowest, unit } = this.about;
        const a = Math.min(Math.max((x - corner[0]) / cell, 0), columns - 1.0001);
        const b = Math.min(Math.max((y - corner[1]) / cell, 0), rows - 1.0001);
        const [i, j] = [Math.floor(a), Math.floor(b)];
        const [p, q, k] = [a - i, b - j, j * columns + i];
        const h = this.heights;
        const low = h[k]! * (1 - p) + h[k + 1]! * p;
        const high = h[k + columns]! * (1 - p) + h[k + columns + 1]! * p;
        return lowest + unit * (low * (1 - q) + high * q);
    }
}
