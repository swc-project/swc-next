export function App({value}: {value: number}) { "use memo"; const unused: number = 0, used: string = String(value); return <div title={used}>{value}</div>; }
