import type { Config } from "tailwindcss";

export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  darkMode: "class",
  theme: {
    extend: {
      colors: {
        canvas: "var(--bg-canvas)",
        surface: "var(--bg-surface)",
        raised: "var(--bg-raised)",
        sunken: "var(--bg-sunken)",
        border: {
          DEFAULT: "var(--border-default)",
          strong: "var(--border-strong)",
        },
        text: {
          primary: "var(--text-primary)",
          secondary: "var(--text-secondary)",
          tertiary: "var(--text-tertiary)",
        },
        accent: {
          DEFAULT: "var(--accent)",
          soft: "var(--accent-soft)",
          ring: "var(--accent-ring)",
          pinned: "var(--accent-pinned)",
        },
        status: {
          new: "var(--status-new)",
          queued: "var(--status-queued)",
          active: "var(--status-active)",
          amended: "var(--status-amended)",
          retired: "var(--status-retired)",
        },
        edge: {
          "depends-on": "var(--edge-depends-on)",
          extends: "var(--edge-extends)",
          cites: "var(--edge-cites)",
          references: "var(--edge-references)",
          targets: "var(--edge-targets)",
          attaches: "var(--edge-attaches)",
        },
      },
      fontFamily: {
        sans: ['"Inter Variable"', "ui-sans-serif", "system-ui", "sans-serif"],
        mono: ['"JetBrains Mono Variable"', "ui-monospace", "monospace"],
      },
      fontSize: {
        xs: ["12px", "16px"],
        sm: ["13px", "20px"],
        base: ["15px", "22px"],
        lg: ["18px", "26px"],
        xl: ["22px", "30px"],
        "2xl": ["28px", "36px"],
      },
      spacing: {
        "0.5": "2px",
        "14": "56px",
        "48": "192px",
        "64": "256px",
      },
    },
  },
} satisfies Config;
