import { curve } from "#app/kit/spring.ts";
import assert from "node:assert/strict";
import { test } from "vitest";

const pointsOf = (easing: string) => easing.slice("linear(".length, -1).split(",").map(Number);

test("a spring starts at 0, ends at 1 and passes the end only when it swings", () => {
  const still = pointsOf(curve(0.38, 1, 0).easing);
  const swinging = pointsOf(curve(0.36, 0.8, 0).easing);

  for (const points of [still, swinging]) {
    assert.equal(points[0], 0);
    assert.equal(points.at(-1), 1);
  }

  assert.ok(Math.max(...still) <= 1);
  assert.ok(Math.max(...swinging) > 1);
});

test("a fast finger brings the part further in the same share of the way", () => {
  const [slow, fast] = [curve(0.38, 1, 0), curve(0.38, 1, -20)];
  const early = ({ duration, easing }: typeof slow) => (pointsOf(easing)[4] ?? 0) / duration;
  assert.ok(early(fast) > early(slow));
  assert.ok(slow.duration < 1_600);
});
