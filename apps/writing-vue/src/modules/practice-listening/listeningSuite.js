export const SUITE_PARTS = ['P1', 'P2', 'P3', 'P4']

/** A library card that can stand for exactly one part of a full listening test. */
export function isSuiteCandidate(card) {
  return card.provider === 'jiufen' && card.available !== false
    && card.parts?.length === 1 && SUITE_PARTS.includes(card.parts[0])
}
