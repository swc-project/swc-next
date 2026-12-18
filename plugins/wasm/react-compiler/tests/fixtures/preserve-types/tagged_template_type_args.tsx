export function App() {
    const out = tag<string>`plain`;
    return <div>{out}</div>;
}
function tag<T>(s: TemplateStringsArray): T { return s.raw as any; }
