import { useRef, useState, type CSSProperties } from 'react';
import { removePhoto, uploadPhoto, type Photo } from './api';
import { useSearch } from '../router';
import { AtlasError } from '../shared_components/atlas-error';
import { FileUpload } from '../shared_components/file_upload';
import { Dots } from '../shared_components/thinking';

const gunmetal = 'var(--gunmetal-black)';
const ivory = 'var(--ivory-white)';
const comic = 'var(--font-comic)';
const corners = '14px 8px 16px 10px / 8px 16px 10px 14px';
const MAX_MB = 10;
const SWIPE_PX = 40;

const errorText = (e: unknown) => (e instanceof Error ? e.message : String(e));

//their photos of themselves, newest first, in a carousel opened on the one in ?photo= when there is one, and below it,
//for the owner, a panel to add more
export function PhotosSection({ initial, firstName, mine }: { initial: Photo[]; firstName: string; mine: boolean }) {
  const [photos, setPhotos] = useState(initial);
  const asked = new URLSearchParams(useSearch()).get('photo');
  const [at, setAt] = useState(() => Math.max(0, initial.findIndex((p) => p.id === asked))); //the photo shown
  const [busy, setBusy] = useState(false); //removing the photo shown
  const [error, setError] = useState<string>();
  const touchX = useRef<number>(undefined);
  const shown = photos[Math.min(at, photos.length - 1)];
  const go = (step: number) => setAt((i) => (i + step + photos.length) % photos.length);

  const remove = (id: string) => {
    setBusy(true);
    setError(undefined);
    removePhoto(id)
      .then(() => {
        setPhotos((all) => all.filter((p) => p.id !== id));
        setAt((i) => Math.max(0, Math.min(i, photos.length - 2)));
      })
      .catch((e) => setError(errorText(e)))
      .finally(() => setBusy(false));
  };

  return (
    <div role="tabpanel">
      <section
        style={styles.section}
        className="comic-panel"
        aria-roledescription="carousel"
        aria-label="Photos"
        onKeyDown={(e) => photos.length > 1 && (e.key === 'ArrowLeft' ? go(-1) : e.key === 'ArrowRight' && go(1))}
      >
        {!shown ? (
          <p>{mine ? "You haven't added any photos yet." : `${firstName} hasn't added any photos yet.`}</p>
        ) : (
          <>
            <div
              style={styles.stage}
              tabIndex={0}
              onTouchStart={(e) => (touchX.current = e.touches[0].clientX)}
              onTouchEnd={(e) => {
                const dx = e.changedTouches[0].clientX - (touchX.current ?? 0);
                if (Math.abs(dx) > SWIPE_PX) go(dx < 0 ? 1 : -1);
              }}
            >
              <img key={shown.id} src={shown.url} alt={`Photo ${at + 1} of ${photos.length}`} style={styles.img} />
              {photos.length > 1 && (
                <>
                  <button className="comic-lift" style={{ ...styles.arrow, left: 12 }} aria-label="Previous photo" onClick={() => go(-1)}>
                    ◀
                  </button>
                  <button className="comic-lift" style={{ ...styles.arrow, right: 12 }} aria-label="Next photo" onClick={() => go(1)}>
                    ▶
                  </button>
                </>
              )}
            </div>
            <div style={styles.bar}>
              <span style={styles.count}>
                {at + 1} of {photos.length}
              </span>
              {mine && (
                <button className="comic-lift" style={styles.remove} disabled={busy} onClick={() => remove(shown.id)}>
                  {busy ? <Dots /> : 'Remove this photo'}
                </button>
              )}
            </div>
            {photos.length > 1 && (
              <div style={styles.thumbs}>
                {photos.map((p, i) => (
                  <button
                    key={p.id}
                    style={{ ...styles.thumb, ...(p.id === shown.id ? styles.thumbOn : {}) }}
                    aria-label={`Show photo ${i + 1}`}
                    aria-current={p.id === shown.id}
                    onClick={() => setAt(i)}
                  >
                    <img src={p.url} alt="" style={styles.thumbImg} />
                  </button>
                ))}
              </div>
            )}
          </>
        )}
        {error && <AtlasError message={error} size={36} />}
      </section>

      {mine && (
        <section style={styles.section} className="comic-panel">
          <h3 style={styles.title}>Add photos</h3>
          <FileUpload
            label="Add photos"
            multiple
            accept="image/jpeg,image/png,image/webp,image/gif"
            maxMb={MAX_MB}
            hint={`JPEG, PNG, WebP or GIF, up to ${MAX_MB} MB`}
            onUpload={(file, progress) =>
              uploadPhoto(file, progress).then((p) => {
                setPhotos((all) => [p, ...all]);
                setAt(0);
              })
            }
          />
        </section>
      )}
    </div>
  );
}

const styles: Record<string, CSSProperties> = {
  section: {
    maxWidth: 1100,
    margin: '0 auto 32px',
    padding: '22px 28px',
    boxSizing: 'border-box',
    background: '#fff',
    borderRadius: 'var(--wobbly)',
    fontSize: 19,
    '--panel-fill': 'var(--pale-blue)',
  } as CSSProperties,
  stage: {
    position: 'relative',
    height: 'min(60vh, 560px)',
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'center',
    background: ivory,
    border: `3px solid ${gunmetal}`,
    borderRadius: corners,
    boxShadow: `3px 4px 0 ${gunmetal}`,
    overflow: 'hidden',
    outlineColor: 'var(--brown-red)',
  },
  img: {
    maxWidth: '100%',
    maxHeight: '100%',
    objectFit: 'contain',
  },
  arrow: {
    position: 'absolute',
    top: 'calc(50% - 22px)',
    width: 44,
    height: 44,
    background: ivory,
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: '50%',
    boxShadow: `2px 3px 0 ${gunmetal}`,
    fontSize: 16,
    cursor: 'pointer',
  },
  bar: {
    margin: '12px 0',
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: 12,
  },
  count: {
    fontFamily: comic,
    fontSize: 20,
    letterSpacing: 1,
  },
  remove: {
    padding: '4px 10px',
    background: 'transparent',
    color: gunmetal,
    border: `2px dashed ${gunmetal}`,
    borderRadius: corners,
    font: 'inherit',
    fontSize: 14,
  },
  thumbs: {
    display: 'flex',
    gap: 10,
    overflowX: 'auto',
    padding: '4px 2px 8px',
  },
  thumb: {
    flex: 'none',
    width: 72,
    height: 72,
    padding: 0,
    background: ivory,
    border: `2px solid ${gunmetal}`,
    borderRadius: corners,
    overflow: 'hidden',
    opacity: 0.6,
    cursor: 'pointer',
  },
  thumbOn: {
    opacity: 1,
    border: '3px solid var(--brown-red)',
  },
  thumbImg: {
    width: '100%',
    height: '100%',
    objectFit: 'cover',
    display: 'block',
  },
  title: {
    margin: '0 0 12px',
    fontFamily: comic,
    fontWeight: 400,
    fontSize: 28,
    letterSpacing: 1.5,
    color: 'var(--brown-red)',
  },
};
