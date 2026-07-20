import { Link } from "@tanstack/react-router";

export function NotFound() {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-4 p-6">
      <p className="font-mono text-text-secondary">no route matches this path</p>
      <Link to="/" className="text-accent hover:underline">
        back to X-Ray
      </Link>
    </div>
  );
}
