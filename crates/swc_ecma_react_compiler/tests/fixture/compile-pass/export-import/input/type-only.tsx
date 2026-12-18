import type Lib = require("shared-runtime");

export function Card({ value }: Lib.Props) {
    return <article>{value}</article>;
}
