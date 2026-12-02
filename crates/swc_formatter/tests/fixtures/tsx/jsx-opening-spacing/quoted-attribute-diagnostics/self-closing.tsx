declare function C(props: { known?: string }): any;
// @ts-expect-error
<C
  extra="x"
/>;
