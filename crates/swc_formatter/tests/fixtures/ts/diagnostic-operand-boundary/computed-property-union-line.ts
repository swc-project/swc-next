interface RecordShape {
  readonly field: string;
  /* @ts-expect-error */
  readonly ["field"]:
    | Promise<string>
    | Promise<number>;
}
