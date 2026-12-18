import { useMemoCache } from './cache'; export function View() { return <p>{useMemoCache(1)}</p>; }
