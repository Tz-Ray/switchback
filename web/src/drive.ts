/** A ride along the finished road, on the right lane, with the eyes as high as the design manual puts them. */

import type { Finished } from './engine.ts';
import type { GroundMap } from './map.ts';
import { add, mix, times, unit, type V3 } from './math.ts';
import type { Camera } from './view.ts';

/** 3.5 feet above the road */
const EYES = 1.0668;
const LANE = 3.6576;
const MPH = 0.44704;

export class Drive {
    station = 0;
    faster = 2;
    going = true;
    private readonly road: Finished;
    private readonly middle: V3;
    private lean = 0;

    constructor(road: Finished, map: GroundMap) {
        this.road = road;
        this.middle = map.middle;
    }

    get length(): number {
        return this.road.step * (this.road.heights.length - 1);
    }

    /** The middle of the right lane, and what the road does there */
    private place(station: number): { at: V3; angle: number; curvature: number; bank: number; grade: number } {
        const { across, banks, heights, step } = this.road;
        const s = Math.min(Math.max(station, 0), this.length - 1e-3);
        const [i, part] = [Math.floor(s / step), (s / step) % 1];
        const of = (k: number, axis: number): number => mix(across[15 * i + 3 * k + axis]!, across[15 * (i + 1) + 3 * k + axis]!, part);
        const point = (k: number): V3 => [of(k, 0) - this.middle[0], of(k, 1) - this.middle[1], of(k, 2)];
        const [centre, edge] = [point(2), point(3)];
        const wide = Math.hypot(edge[0] - centre[0], edge[1] - centre[1]);
        const at = add(centre, times([edge[0] - centre[0], edge[1] - centre[1], edge[2] - centre[2]], LANE / 2 / wide));
        const [a, b] = [banks[i]!, banks[i + 1]!];
        const grade = (heights[i + 1]! - heights[i]!) / step;
        const curvature = mix(a[1], b[1], part);
        return { at, angle: mix(a[0], b[0], part), curvature, bank: mix(a[2] * Math.sign(a[1]), b[2] * Math.sign(b[1]), part), grade };
    }

    move(seconds: number): void {
        if (!this.going) return;
        this.station += this.road.report.speed * MPH * this.faster * seconds;
        if (this.station >= this.length) {
            this.station = this.length;
            this.going = false;
        }
    }

    camera(): Camera {
        const here = this.place(this.station);
        const eye = add(here.at, [0, 0, EYES]);
        // One looks to where one will be in about two seconds.
        const ahead = this.place(this.station + 24);
        let way: V3 = [ahead.at[0] - here.at[0], ahead.at[1] - here.at[1], ahead.at[2] - here.at[2]];
        if (Math.hypot(...way) < 5) way = [Math.cos(here.angle), Math.sin(here.angle), here.grade];
        way = unit(way);
        this.lean += 0.15 * (here.bank - this.lean);
        // Banked down to the left in a curve to the left
        const left: V3 = [-Math.sin(here.angle), Math.cos(here.angle), 0];
        const up = unit(add([0, 0, 1], times(left, this.lean)));
        return { eye, at: add(eye, times(way, 100)), up, angle: 1.0, near: 0.4, far: 14000, outside: 1 };
    }

    /** What the signs would say */
    signs(): string[] {
        const { grade, curvature, bank } = this.place(this.station);
        const signs = [
            `${this.road.report.speed} mph × ${this.faster}`,
            `${(this.station / 1000).toFixed(2)} of ${(this.length / 1000).toFixed(2)} km`,
            `${Math.abs(100 * grade).toFixed(1)} % ${grade >= 0 ? 'up' : 'down'}`,
        ];
        if (Math.abs(curvature) > 1e-4) {
            signs.push(`${curvature > 0 ? 'left' : 'right'} with ${(1 / Math.abs(curvature)).toFixed(0)} m, banked ${Math.abs(100 * bank).toFixed(1)} %`);
        }
        return signs;
    }
}
