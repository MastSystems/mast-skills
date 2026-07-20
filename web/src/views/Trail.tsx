import { useParams } from "@tanstack/react-router";

export function Trail() {
  const { specId } = useParams({ from: "/trail/$specId" });
  return (
    <div className="flex h-full flex-col p-6">
      <h1 className="font-mono text-xl font-semibold">trail · {specId}</h1>
      <p className="mt-2 text-text-secondary">Dependency Trail — dagre DAG, direction toggle, depth slider.</p>
    </div>
  );
}
