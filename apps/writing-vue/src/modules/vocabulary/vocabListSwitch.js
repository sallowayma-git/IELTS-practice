export function createVocabularyListSwitch(load, commit) {
  let tail = Promise.resolve()
  return listId => {
    const request = tail.then(async () => {
      const selection = await load(listId)
      if (selection?.listId !== listId) return null
      await commit(listId)
      return selection
    })
    tail = request.catch(() => undefined)
    return request
  }
}
