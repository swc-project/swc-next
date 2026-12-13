export const a = (
  <div>
    {/* eslint-disable-next-line react/no-danger */}
    <div dangerouslySetInnerHTML={{ __html: someVeryLongHtmlVariableName + anotherVeryLongHtmlVariableName }} />
  </div>
);
