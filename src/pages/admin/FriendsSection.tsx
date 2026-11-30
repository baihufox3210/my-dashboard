import { useEffect, useState } from 'react'
import ConfirmDialog from '../../components/ConfirmDialog'
import FileDropzone from '../../components/FileDropzone'
import useEscapeKey from '../../components/useEscapeKey'
import { createFriend, deleteFriend, fetchFriends, updateFriend, updateFriendOrder } from '../../features/blog/api'
import type { Friend } from '../../features/blog/article'
import { getPublicPath } from '../../routes/routes'
import { coverImageStyle } from '../../features/blog/media'

const defaultAvatarPosition = '50% 50%'
const defaultAvatarScale = 1

type SectionProps = { onMessage: (message: string) => void }

function FriendsSection({ onMessage }: SectionProps) {
  const [busy, setBusy] = useState(false)
  const [friends, setFriends] = useState<Friend[]>([])
  const [editingFriend, setEditingFriend] = useState<Friend | null>(null)
  const [friendToDelete, setFriendToDelete] = useState<Friend | null>(null)
  const [friendName, setFriendName] = useState('')
  const [friendIntroduction, setFriendIntroduction] = useState('')
  const [friendUrl, setFriendUrl] = useState('')
  const [friendAvatar, setFriendAvatar] = useState<File | null>(null)
  const [avatarPosition, setAvatarPosition] = useState(defaultAvatarPosition)
  const [avatarScale, setAvatarScale] = useState(defaultAvatarScale)
  const [friendModalOpen, setFriendModalOpen] = useState(false)
  const [draggedIndex, setDraggedIndex] = useState<number | null>(null)

  useEffect(() => {
    fetchFriends().then(setFriends).catch((error: unknown) => onMessage(error instanceof Error ? error.message : '無法載入後台資料。'))
  }, [onMessage])

  function startFriendEdit(friend?: Friend) {
    setEditingFriend(friend ?? null); setFriendName(friend?.name ?? ''); setFriendIntroduction(friend?.introduction ?? ''); setFriendUrl(friend?.url ?? ''); setFriendAvatar(null)
    setAvatarPosition(friend?.avatarPosition ?? defaultAvatarPosition); setAvatarScale(friend?.avatarScale ?? defaultAvatarScale)
    setFriendModalOpen(true); onMessage('')
  }

  // A newly picked photo starts centered at 100%, so an old crop never carries over to it.
  function chooseAvatar(file: File | null) {
    setFriendAvatar(file); setAvatarPosition(defaultAvatarPosition); setAvatarScale(defaultAvatarScale)
  }

  function closeFriendModal() {
    if (busy) return
    setFriendModalOpen(false); setEditingFriend(null); setFriendName(''); setFriendIntroduction(''); setFriendUrl(''); setFriendAvatar(null)
    setAvatarPosition(defaultAvatarPosition); setAvatarScale(defaultAvatarScale)
  }

  useEscapeKey(friendModalOpen, closeFriendModal, 10)

  async function saveFriend(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault(); setBusy(true); onMessage('')
    const form = new FormData(); form.set('name', friendName); form.set('introduction', friendIntroduction); form.set('url', friendUrl)
    if (friendAvatar) form.set('avatar', friendAvatar)
    form.set('avatarPosition', avatarPosition); form.set('avatarScale', String(avatarScale))
    try {
      const saved = editingFriend ? await updateFriend(editingFriend.id, form) : await createFriend(form)
      setFriends((current) => editingFriend ? current.map((item) => item.id === saved.id ? saved : item) : [...current, saved])
      setFriendModalOpen(false); setEditingFriend(null); setFriendName(''); setFriendIntroduction(''); setFriendUrl(''); setFriendAvatar(null)
      setAvatarPosition(defaultAvatarPosition); setAvatarScale(defaultAvatarScale)
      onMessage(editingFriend ? '朋友資料已更新。' : '朋友已新增。')
    } catch (error) { onMessage(error instanceof Error ? error.message : '儲存失敗。') }
    finally { setBusy(false) }
  }

  function moveFriend(from: number, to: number) {
    if (from === to || to < 0 || to >= friends.length) return
    setFriends((current) => {
      const next = [...current]
      const [item] = next.splice(from, 1)
      if (!item) return current
      next.splice(to, 0, item)
      return next
    })
    setDraggedIndex(to)
  }

  async function finishDrag() {
    if (draggedIndex === null) return
    setDraggedIndex(null)
    setBusy(true)
    try {
      setFriends(await updateFriendOrder(friends.map((friend) => friend.id)))
      onMessage('朋友排序已儲存。')
    } catch (error) {
      onMessage(error instanceof Error ? error.message : '朋友排序儲存失敗。')
      fetchFriends().then(setFriends).catch(() => undefined)
    } finally { setBusy(false) }
  }

  async function removeFriend(friend: Friend) {
    setBusy(true); onMessage('')
    try { await deleteFriend(friend.id); setFriends((current) => current.filter((item) => item.id !== friend.id)); setFriendToDelete(null); onMessage(`已刪除「${friend.name}」。`) }
    catch (error) { onMessage(error instanceof Error ? error.message : '刪除失敗。') }
    finally { setBusy(false) }
  }

  return <>
    <section className="admin-friends-manager">
          <div className="admin-friends-heading"><div><p className="admin-kicker">FRIENDS DIRECTORY</p><h2>朋友連結</h2><p>管理公開 Friends 頁面上的人物卡片。</p></div><div className="admin-friends-actions"><a className="ui-button ui-button-primary" href={getPublicPath('friends')} target="_blank" rel="noreferrer">預覽頁面 ↗</a><button type="button" className="ui-button ui-button-primary" onClick={() => startFriendEdit()}>＋ 新增朋友</button></div></div>
          <div className="admin-friend-list">{friends.length ? friends.map((friend, index) => <article key={friend.id} className={`admin-friend-row${draggedIndex === index ? ' is-dragging' : ''}`} onPointerDown={(event) => { if (event.button !== 0 || busy) return; event.currentTarget.setPointerCapture(event.pointerId); setDraggedIndex(index) }} onPointerMove={(event) => { if (draggedIndex === null) return; const rows = [...event.currentTarget.parentElement?.querySelectorAll<HTMLElement>('.admin-friend-row') ?? []]; const target = rows.findIndex((row) => event.clientY < row.getBoundingClientRect().top + row.getBoundingClientRect().height / 2); moveFriend(draggedIndex, target < 0 ? rows.length - 1 : target) }} onPointerUp={() => void finishDrag()} onPointerCancel={() => setDraggedIndex(null)}><span className="music-drag-handle" aria-label="拖曳排序">⋮⋮</span>{friend.avatarUrl ? <img loading="lazy" decoding="async" src={friend.avatarUrl} alt="" style={coverImageStyle({ coverImagePosition: friend.avatarPosition, coverImageScale: friend.avatarScale })} /> : <span className="admin-friend-avatar-fallback">{friend.name.slice(0, 1)}</span>}<div><strong>{friend.name}</strong><p>{friend.introduction || '尚未填寫自介'}</p><a href={friend.url} target="_blank" rel="noreferrer" onPointerDown={(event) => event.stopPropagation()}>{friend.url}</a></div><div className="admin-friend-actions" onPointerDown={(event) => event.stopPropagation()}><button type="button" className="ui-button ui-button-secondary ui-button-small" onClick={() => startFriendEdit(friend)}>編輯</button><button type="button" className="ui-button ui-button-danger ui-button-small" disabled={busy} onClick={() => setFriendToDelete(friend)}>刪除</button></div></article>) : <p className="admin-friend-empty">尚未新增朋友，建立第一張卡片吧。</p>}</div>
          {friendModalOpen && <div className="friend-modal-backdrop" onMouseDown={(event) => { if (event.target === event.currentTarget) closeFriendModal() }}><section className="friend-modal" role="dialog" aria-modal="true" aria-labelledby="friend-modal-title"><header className="friend-modal-heading"><div><p className="admin-kicker">FRIENDS DIRECTORY</p><h2 id="friend-modal-title">{editingFriend ? '編輯朋友' : '新增朋友'}</h2></div><button type="button" className="friend-modal-close" aria-label="關閉" onClick={closeFriendModal}>×</button></header>
            <form className="admin-friend-form" onSubmit={saveFriend}><div className="admin-form-grid"><div className="admin-field span-two">頭像 <FileDropzone title="上傳朋友頭像" shape="avatar" file={friendAvatar} previewUrl={editingFriend?.avatarUrl} imagePosition={avatarPosition} imageScale={avatarScale} onImagePositionChange={setAvatarPosition} onImageScaleChange={setAvatarScale} onFile={chooseAvatar} /></div>
              <label className="admin-field">名稱<input required maxLength={120} value={friendName} onChange={(event) => setFriendName(event.target.value)} placeholder="朋友名稱" /></label>
              <label className="admin-field">網站連結<input required type="url" value={friendUrl} onChange={(event) => setFriendUrl(event.target.value)} placeholder="https://example.com" /></label>
              <label className="admin-field span-two">自我介紹 <small>最多 1000 字</small><textarea rows={3} maxLength={1000} value={friendIntroduction} onChange={(event) => setFriendIntroduction(event.target.value)} placeholder="簡單介紹一下這位朋友…" /></label>
            </div><div className="friend-modal-footer"><button type="button" className="ui-button ui-button-secondary" disabled={busy} onClick={closeFriendModal}>取消</button><button className="ui-button ui-button-primary" disabled={busy}>{busy ? '儲存中…' : editingFriend ? '儲存編輯' : '新增朋友'}</button></div></form>
          </section></div>}
        </section>
    <ConfirmDialog
      open={Boolean(friendToDelete)}
      title="刪除這位朋友？"
      message={friendToDelete ? `「${friendToDelete.name}」刪除後將無法復原。` : ''}
      busy={busy}
      onConfirm={() => friendToDelete ? removeFriend(friendToDelete) : undefined}
      onCancel={() => { if (!busy) setFriendToDelete(null) }}
    />
  </>
}

export default FriendsSection
