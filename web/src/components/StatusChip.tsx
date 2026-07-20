import type { Status } from "@/domain";
import { cn } from "@/lib/cn";

const styles: Record<Status, string> = {
  pending: "bg-zinc-100 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300",
  queued: "bg-amber-100 text-amber-700 dark:bg-amber-950 dark:text-amber-300",
  active: "bg-emerald-100 text-emerald-700 dark:bg-emerald-950 dark:text-emerald-300",
  amended: "bg-sky-100 text-sky-700 dark:bg-sky-950 dark:text-sky-300",
  retired: "bg-zinc-100 text-zinc-500 line-through dark:bg-zinc-800",
  draft: "bg-zinc-100 text-zinc-600 italic dark:bg-zinc-800 dark:text-zinc-400",
  unset: "bg-zinc-100 text-zinc-500 dark:bg-zinc-800",
};

export function StatusChip({ status, className }: { status: Status; className?: string }) {
  return (
    <span
      className={cn(
        "inline-flex items-center rounded px-1.5 py-0.5 font-mono text-xs",
        styles[status],
        className,
      )}
    >
      {status}
    </span>
  );
}
