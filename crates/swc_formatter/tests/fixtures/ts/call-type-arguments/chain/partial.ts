expectTypeOf(module.getOptions!).parameter(0).toEqualTypeOf<Partial<{ enabled?: boolean | undefined, timeout?: string | number | undefined }> | undefined>();
