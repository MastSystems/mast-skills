import { useParams, Link } from "@tanstack/react-router";
import { useDomain } from "@/services/domain";

export function Domain() {
  const { domainId } = useParams({ from: "/domain/$domainId" });
  const { data, isLoading, error } = useDomain(domainId);

  if (isLoading) return <div className="p-4 text-text-secondary">Loading…</div>;
  if (error) return <div className="p-4 text-red-500">Failed to load domain.</div>;
  if (!data) return null;

  return (
    <div className="p-4 space-y-6">
      <Link to="/" className="text-accent">&larr; Back to X-Ray</Link>
      <h1 className="font-mono text-lg">Domain: {data.domainId}</h1>

      <section>
        <h2 className="text-sm uppercase text-text-secondary mb-2">Components ({data.components.length})</h2>
        <ul className="space-y-1">
          {data.components.map((c) => (
            <li key={c.id} className="font-mono text-sm">{c.name}</li>
          ))}
        </ul>
      </section>

      <section>
        <h2 className="text-sm uppercase text-text-secondary mb-2">Attached specs ({data.attachedSpecs.length})</h2>
        <ul className="space-y-1">
          {data.attachedSpecs.map((s) => (
            <li key={s.id} className="font-mono text-sm">
              <Link to="/spec/$specId" params={{ specId: s.id }} className="text-accent hover:underline">
                {s.id}
              </Link>
              <span className="text-text-secondary"> — {s.title}</span>
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
