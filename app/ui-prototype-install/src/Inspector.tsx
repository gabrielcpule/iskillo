// PROTOTYPE chrome: shows the full in-memory state after each action ("surface the state").
export function Inspector({ title, data }: { title: string; data: unknown }) {
  if (import.meta.env.PROD) return null;
  return (
    <details className="inspector">
      <summary>Prototype state: {title}</summary>
      <pre>{JSON.stringify(data, null, 2)}</pre>
    </details>
  );
}
