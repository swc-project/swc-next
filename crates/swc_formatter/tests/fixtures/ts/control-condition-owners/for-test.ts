declare function check(value: number): void;
for (; (// @ts-expect-error
check("value")); ) {}
