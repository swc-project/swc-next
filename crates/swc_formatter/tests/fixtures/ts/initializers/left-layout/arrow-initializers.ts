export const handler: Handler<APIGatewayProxyEvent, APIGatewayProxyResult> = async (event) => ({ statusCode: 200 });
export const runWithAnAnnotationThatDoesNotHaveAnInternalBreak: Handler = async () => ({ statusCode: 200 });
export const shortHandler: Handler<Request, Result> = (event) => event.result;
