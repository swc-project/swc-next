export default function useResponse<R>(value: R): R;
export default function useResponse<R, T>(value: R, map: (value: R) => T): T;
export default function useResponse<R, T>(value: R, map?: (value: R) => T): R | T {
    "use memo";
    return map ? map(value) : value;
}
