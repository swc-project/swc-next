export function useValue(list: any) {
  "use memo";
  return (list?.profile).name;
}
