export function App({ obj }: { obj: { a: number } }) {
    const v: { a: number } = obj;
    return <div>{v.a}</div>;
}
