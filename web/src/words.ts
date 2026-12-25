/** What the page says about a finished road */

import type { Finding, Finished } from './engine.ts';

export const million = (x: number): string => (x / 1e6).toFixed(2);

/** What the road costs, and how much less it could cost at best. The proof is about roads that keep the rules, so it says nothing about others. */
export function money({ cost, proof, findings }: Pick<Finished['report'], 'cost' | 'proof' | 'findings'>): string {
    const paid = `Paving is $${million(cost.paving)} million and earthworks $${million(cost.earthworks)} million. `;
    if (findings.some((x) => x.must && !x.kept)) return `${paid}No heights on this line that keep all rules were found.`;
    const { above, bound } = proof;
    const more = above === null ? `$${million(cost.earthworks - bound)} million` : `${(100 * above).toFixed(1)} %`;
    return (
        `${paid}It is proven that on this line no heights within the rules make the earthworks cheaper than $${million(bound)} million, ` +
        `so these are at most ${more} above the least. Another line may still be cheaper.`
    );
}

/** How many rules are kept, and how much of the advice */
export function rules(findings: Finding[]): string {
    const kept = (must: boolean): string => {
        const all = findings.filter((x) => x.must === must);
        return `${all.filter((x) => x.kept).length} of ${all.length}`;
    };
    return `Rules that must hold: ${kept(true)} kept. Advice: ${kept(false)} followed.`;
}
