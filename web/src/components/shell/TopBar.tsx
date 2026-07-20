import { Link } from "@tanstack/react-router";
import { cn } from "@/lib/cn";

const tabs = [
  { to: "/", label: "X-Ray" },
  { to: "/board", label: "Board" },
] as const;

export function TopBar() {
  return (
    <header className="flex h-14 items-center gap-4 border-b border-border bg-surface px-6">
      <Link to="/" className="font-mono text-base font-semibold tracking-tight">
        MAST
      </Link>
      <nav className="flex items-center gap-1">
        {tabs.map((tab) => (
          <Link
            key={tab.to}
            to={tab.to}
            className={cn(
              "rounded-md px-3 py-1.5 text-sm text-text-secondary hover:bg-raised hover:text-text-primary",
            )}
            activeProps={{ className: "bg-raised text-text-primary" }}
          >
            {tab.label}
          </Link>
        ))}
      </nav>
      <div className="ml-auto flex items-center gap-3">
        <button
          type="button"
          onClick={() => {
            const isDark = document.documentElement.classList.toggle("dark");
            localStorage.setItem("mast.theme", isDark ? "dark" : "light");
          }}
          className="rounded-md border border-border px-2 py-1 text-xs text-text-secondary hover:text-text-primary"
        >
          theme
        </button>
      </div>
    </header>
  );
}
