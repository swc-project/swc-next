// @ts-expect-error
const value = missing as
  | FirstLongTypeName<WithGeneric>
  | SecondLongTypeName<WithGeneric>
  | Third;
