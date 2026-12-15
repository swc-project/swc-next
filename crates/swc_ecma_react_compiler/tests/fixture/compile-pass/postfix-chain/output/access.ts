export function useNames(list: any) {
    "use memo";
    return list?.profile.name;
}
