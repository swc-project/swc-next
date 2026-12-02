// @ts-expect-error
const value = missing satisfies

  | FirstLongTypeName<WithGeneric>
  | SecondLongTypeName<WithGeneric>
  | Third;
