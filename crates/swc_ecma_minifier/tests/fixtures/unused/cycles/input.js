export function createScheduler(queue) {
  let didScheduleMicrotask = false
  const taskHeap = []
  function pingPrefetchScheduler() {
    if (didScheduleMicrotask) return
    didScheduleMicrotask = true
    queueMicrotask(processQueueInMicrotask)
  }
  function processQueueInMicrotask() {
    didScheduleMicrotask = false
    let task = taskHeap.pop()
    while (task !== undefined) {
      task.run()
      task = taskHeap.pop()
    }
    if (taskHeap.length) pingPrefetchScheduler()
  }
  return queue.length
}
export function functions(e) { function a() { return b() + b() } function b() { return a() + a() } return e }
export function expressions(e) { var a = function () { return b() + b() }, b = function () { return a() + a() }; return e }
export function used(e) { function a() { return b() + b() } function b() { return a() + a() } return [a, a] }
