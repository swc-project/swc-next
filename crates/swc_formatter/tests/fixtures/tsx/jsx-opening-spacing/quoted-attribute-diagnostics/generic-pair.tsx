declare function C<T>(props: { known?: string }): any;
// @ts-ignore
<C<MissingType>
  extra="x"
></C>;
