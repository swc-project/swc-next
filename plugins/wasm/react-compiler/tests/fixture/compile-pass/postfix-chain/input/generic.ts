export function useValue(list: any) { "use memo"; return list?.getName<string>?.(); }
