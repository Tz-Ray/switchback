declare module 'virtual:engine' {
    /** The compiled engine, compressed, as base64 */
    const base64: string;
    export default base64;
}

declare module 'virtual:sites' {
    /** Each site: its description, its heights as `pack` makes them, and a road that was laid out before; compressed, as base64 */
    const sites: { about: string; heights: string; road: string }[];
    export default sites;
}
