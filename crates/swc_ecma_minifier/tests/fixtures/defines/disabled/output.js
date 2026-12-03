export function f(e){return process.env.NODE_ENV!=="production"&&e("development"),e(process.env.NODE_ENV,process.env.NODE_ENV.length),process.env.OTHER}
