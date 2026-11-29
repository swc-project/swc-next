type RecordShape = {
  field: string;
  // @ts-expect-error
  field:
    | Promise<string>
    | Promise<number>;
};
