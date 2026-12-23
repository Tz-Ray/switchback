/** Looks at the map from above. Drag to move it, drag with the right button or with Shift to turn it, use the wheel or two fingers to come closer. */

import type { GroundMap, Place } from './map.ts';
import { add, cross, look, multiply, perspective, project, sub, times, unit, type V3 } from './math.ts';
import type { Camera } from './view.ts';

const ANGLE = 0.7;

export class Orbit {
    /** What is in the middle of the screen, seen from the middle of the map */
    at: V3 = [0, 0, 0];
    away = 5000;
    /** Which way it looks, from north to east, and how steeply down */
    turn = 0;
    tilt = 0.9;
    private map: GroundMap | undefined;

    /** Moves so that all these places are on a screen of this shape, with some room around them. */
    show(map: GroundMap, places: Place[], aspect: number): void {
        this.map = map;
        const [cx, cy] = map.middle;
        const all = places.map((p): V3 => [p[0] - cx, p[1] - cy, map.height(p)]);
        this.at = all[0]!;
        this.away = 5000;
        for (let i = 0; i < 12; i++) {
            const camera = this.camera();
            const matrix = multiply(perspective(camera.angle, aspect, camera.near, camera.far), look(camera.eye, camera.at, camera.up));
            const seen = all.map((p) => project(matrix, p)).filter((p) => p !== null);
            const [xs, ys] = [seen.map((p) => p[0]), seen.map((p) => p[1])];
            const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
            this.move((-(x0 + x1) / 4) * aspect * 100, ((y0 + y1) / 4) * 100, 100);
            this.zoom(Math.max(x1 - x0, y1 - y0) / 2 / 0.78);
        }
    }

    private settle(): void {
        if (!this.map) return;
        const { cell, columns, rows } = this.map.about;
        const [w, h] = [(cell * (columns - 1)) / 2, (cell * (rows - 1)) / 2];
        const [cx, cy] = this.map.middle;
        const [x, y] = [Math.min(Math.max(this.at[0], -w), w), Math.min(Math.max(this.at[1], -h), h)];
        this.at = [x, y, this.map.height([x + cx, y + cy])];
        this.away = Math.min(Math.max(this.away, 60), 14000);
        this.tilt = Math.min(Math.max(this.tilt, 0.12), 1.55);
    }

    camera(): Camera {
        const flat = Math.cos(this.tilt);
        const forward: V3 = [Math.sin(this.turn) * flat, Math.cos(this.turn) * flat, -Math.sin(this.tilt)];
        let eye = sub(this.at, times(forward, this.away));
        if (this.map) {
            const [cx, cy] = this.map.middle;
            const lowest = this.map.contains([eye[0] + cx, eye[1] + cy]) ? this.map.height([eye[0] + cx, eye[1] + cy]) + 8 : -Infinity;
            eye = [eye[0], eye[1], Math.max(eye[2], lowest)];
        }
        const up: V3 = [Math.sin(this.turn), Math.cos(this.turn), flat > 0.2 ? 1 : 0.3];
        return { eye, at: this.at, up, angle: ANGLE, near: this.away / 60, far: this.away * 6 + 12000, outside: 0 };
    }

    /** Moves by so many pixels, on a screen that is `height` pixels high. */
    move(dx: number, dy: number, height: number): void {
        const size = (2 * this.away * Math.tan(ANGLE / 2)) / height;
        const [s, c] = [Math.sin(this.turn), Math.cos(this.turn)];
        const [right, ahead] = [-dx * size, (dy * size) / Math.max(Math.sin(this.tilt), 0.35)];
        this.at = [this.at[0] + right * c + ahead * s, this.at[1] - right * s + ahead * c, this.at[2]];
        this.settle();
    }

    rotate(turn: number, tilt: number): void {
        this.turn += turn;
        this.tilt += tilt;
        this.settle();
    }

    zoom(factor: number): void {
        this.away *= factor;
        this.settle();
    }
}

/** Where the ground is under a place on the screen, both from -1 to 1 */
export function pick(map: GroundMap, camera: Camera, x: number, y: number, aspect: number): Place | null {
    const forward = unit(sub(camera.at, camera.eye));
    const right = unit(cross(forward, camera.up));
    const up = cross(right, forward);
    const size = Math.tan(camera.angle / 2);
    const way = unit(add(add(forward, times(right, x * size * aspect)), times(up, y * size)));
    const [cx, cy] = map.middle;
    const above = (t: number): number | null => {
        const p = add(camera.eye, times(way, t));
        const place: Place = [p[0] + cx, p[1] + cy];
        return map.contains(place) ? p[2] - map.height(place) : null;
    };
    let last = 0;
    for (let t = camera.near; t < camera.far; t += Math.max(4, t * 0.004)) {
        const h = above(t);
        if (h !== null && h <= 0) {
            let [a, b] = [last, t];
            for (let i = 0; i < 24; i++) {
                const middle = (a + b) / 2;
                if ((above(middle) ?? 1) > 0) a = middle;
                else b = middle;
            }
            const p = add(camera.eye, times(way, b));
            return [p[0] + cx, p[1] + cy];
        }
        last = t;
    }
    return null;
}
