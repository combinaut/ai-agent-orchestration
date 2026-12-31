/** The sign inside a round state mark. */
export type Sign = "work" | "asks" | "stuck" | "fail" | "okay" | "calm";

interface Shape {
  filled: boolean;
  path: string;
}

export const marks: Record<Sign, Shape> = {
  work: { filled: false, path: "M10 3a7 7 0 0 1 7 7" },
  asks: {
    filled: true,
    path: "M7.6 7.8a2.5 2.5 0 1 1 3.6 2.2c-.9.45-1.2.9-1.2 1.7M10 14.3v.01",
  },
  stuck: { filled: true, path: "M10 5.8v4.7M10 14v.01" },
  fail: { filled: true, path: "M7 7l6 6M13 7l-6 6" },
  okay: { filled: true, path: "M6.2 10.3l2.7 2.7 5-5.5" },
  calm: { filled: false, path: "" },
};
