export const icons = {
  todo: "M3 6l2 2 3-4M3 13l2 2 3-4M3 20l2 2 3-4M12 6h9M12 13h9M12 20h9",
  agents:
    "M12 3v3M7 6h10a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V9a3 3 0 0 1 3-3zM2 12v3M22 12v3M9 12v1.5M15 12v1.5M9.5 16.5h5",
  prs: "M3.5 6a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0M3.5 18a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0M15.5 18a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0-5 0M6 8.5v7M13 6h3a2 2 0 0 1 2 2v7.5M15 4l-2 2 2 2",
  machine:
    "M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM9 9h6v6H9zM9 1v3M15 1v3M9 20v3M15 20v3M1 9h3M1 15h3M20 9h3M20 15h3",
  safety: "M5 11h14v10H5zM8 11V7a4 4 0 0 1 8 0v4",
  more: "M4.2 12a.8.8 0 1 0 1.6 0a.8.8 0 1 0-1.6 0M11.2 12a.8.8 0 1 0 1.6 0a.8.8 0 1 0-1.6 0M18.2 12a.8.8 0 1 0 1.6 0a.8.8 0 1 0-1.6 0",
  back: "M15 4.5L7.5 12l7.5 7.5",
  down: "M12 4v16M5 13l7 7 7-7",
  go: "M8.5 4.5L16 12l-7.5 7.5",
  cloud: "M4 4l16 16M7 18a4 4 0 0 1-.5-8M10 7a5 5 0 0 1 7.5 3.5A3.7 3.7 0 0 1 19.5 17",
  out: "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
} as const;

export type IconName = keyof typeof icons;

interface FilledIcon {
  solid: string;
  line?: string;
  /** Drawn in the colour of the ground. */
  cut?: string;
}

/** The icons of the open screen. */
export const filledIcons: Partial<Record<IconName, FilledIcon>> = {
  todo: {
    solid:
      "M8.5 3h7a5.5 5.5 0 0 1 5.5 5.5v7a5.5 5.5 0 0 1-5.5 5.5h-7a5.5 5.5 0 0 1-5.5-5.5v-7a5.5 5.5 0 0 1 5.5-5.5z",
    cut: "M7 9l1.5 1.5L11 7.5M7 15.5L8.5 17 11 14M14 9.5h3.5M14 16h3.5",
  },
  agents: {
    solid: "M8 6h8a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4h-8a4 4 0 0 1-4-4v-6a4 4 0 0 1 4-4z",
    line: "M12 2.5V6M2 12v3M22 12v3",
    cut: "M9 11.5V13M15 11.5V13M9.5 16.5h5",
  },
  prs: {
    solid:
      "M3.2 6a2.8 2.8 0 1 0 5.6 0a2.8 2.8 0 1 0-5.6 0M3.2 18a2.8 2.8 0 1 0 5.6 0a2.8 2.8 0 1 0-5.6 0M15.2 18a2.8 2.8 0 1 0 5.6 0a2.8 2.8 0 1 0-5.6 0",
    line: "M6 8.5v7M13 6h3a2 2 0 0 1 2 2v7.5M15 3.8L12.8 6 15 8.2",
  },
  machine: {
    solid: "M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
    line: "M9 1v3M15 1v3M9 20v3M15 20v3M1 9h3M1 15h3M20 9h3M20 15h3",
    cut: "M9 9h6v6H9z",
  },
  safety: {
    solid: "M5 11h14v10H5z",
    line: "M8 11V7a4 4 0 0 1 8 0v4",
    cut: "M12 15v2",
  },
  more: {
    solid:
      "M3.3 12a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0-3.4 0M10.3 12a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0-3.4 0M17.3 12a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0-3.4 0",
  },
};
