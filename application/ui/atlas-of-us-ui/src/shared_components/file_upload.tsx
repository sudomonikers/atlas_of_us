import { useRef, useState, type CSSProperties, type DragEvent } from 'react';
import { AtlasError } from './atlas-error';
import { Dots } from './thinking';

const gunmetal = 'var(--gunmetal-black)';
const corners = '14px 8px 16px 10px / 8px 16px 10px 14px';

interface FileUploadProps {
  onUpload: (file: File, progress: (fraction: number) => void) => Promise<unknown>; //sends one file, reporting how much is sent when it can. A failure's message is shown under it
  label?: string; //the button's
  accept?: string; //for the file picker, e.g. ".pdf,.png"
  maxMb?: number; //bigger files are turned away before onUpload
  hint?: string; //what can be uploaded, shown beside the button
  disabled?: boolean;
  multiple?: boolean; //takes several files at once, sent one after another
}

//a dashed drop zone with a button to pick a file, or several with `multiple`, that sends them one at a time and shows
//how far along it is and how it went
export function FileUpload({ onUpload, label = 'Attach a file', accept, maxMb, hint, disabled, multiple }: FileUploadProps) {
  const [uploading, setUploading] = useState<{ at: number; of: number }>(); //which file is being sent, from 0
  const [over, setOver] = useState(false); //a file is being dragged over it
  const [error, setError] = useState<string>();
  const [progress, setProgress] = useState<number>(); //0 to 1 of the file being sent, once onUpload reports it
  const [done, setDone] = useState<string>(); //what was sent last time
  const picker = useRef<HTMLInputElement>(null);
  const off = disabled || !!uploading;

  const upload = async (list: FileList | null | undefined) => {
    const files = [...(list ?? [])].slice(0, multiple ? undefined : 1);
    if (picker.current) picker.current.value = ''; //so the same file can be picked again after a failure
    if (!files.length || off) return;
    setError(undefined);
    setDone(undefined);
    const failed: string[] = [];
    let sent = 0;
    for (const [at, file] of files.entries()) {
      setUploading({ at, of: files.length });
      setProgress(undefined);
      try {
        if (maxMb && file.size > maxMb * 1024 * 1024) throw new Error(`Files can be up to ${maxMb} MB.`);
        await onUpload(file, setProgress);
        sent++;
      } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        failed.push(files.length > 1 ? `${file.name}: ${message}` : message);
      }
    }
    setUploading(undefined);
    if (sent) setDone(files.length > 1 ? `${sent} files` : files[0].name);
    if (failed.length) setError(failed.join(' · '));
  };
  //how far along all of them are, 0 to 1
  const overall = uploading ? (uploading.at + (progress ?? 0)) / uploading.of : 0;
  const drag = (e: DragEvent, entering: boolean) => {
    e.preventDefault();
    setOver(entering && !off);
  };

  return (
    <div style={styles.wrap}>
      <div
        style={{ ...styles.zone, ...(over ? styles.zoneOver : {}), ...(off ? styles.disabled : {}) }}
        onDragOver={(e) => drag(e, true)}
        onDragLeave={(e) => drag(e, false)}
        onDrop={(e) => {
          drag(e, false);
          upload(e.dataTransfer.files);
        }}
      >
        <button className="comic-lift" style={styles.button} disabled={off} onClick={() => picker.current?.click()}>
          {uploading ? (
            <>
              Uploading{uploading.of > 1 && ` ${uploading.at + 1} of ${uploading.of}`}
              {progress === undefined ? <Dots /> : ` · ${Math.round(overall * 100)}%`}
            </>
          ) : (
            label
          )}
        </button>
        <span style={styles.hint}>{`${hint ? `${hint}, ` : ''}or drop ${multiple ? 'them' : 'it'} here`}</span>
        <input ref={picker} type="file" accept={accept} multiple={multiple} hidden onChange={(e) => upload(e.target.files)} />
      </div>
      {uploading && (progress !== undefined || uploading.of > 1) && (
        <div style={styles.track} role="progressbar" aria-label="Upload progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(overall * 100)}>
          <div style={{ ...styles.fill, width: `${overall * 100}%` }} />
        </div>
      )}
      {done && !uploading && <span style={styles.done} role="status">✓ {done} uploaded.</span>}
      {error && <AtlasError message={error} size={36} />}
    </div>
  );
}

const styles: Record<string, CSSProperties> = {
  wrap: {
    display: 'flex',
    flexDirection: 'column',
    gap: 8,
  },
  zone: {
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '8px 12px',
    padding: '10px 12px',
    border: `2px dashed ${gunmetal}`,
    borderRadius: corners,
    transition: 'background 120ms',
  },
  zoneOver: {
    background: 'var(--pale-blue)',
  },
  button: {
    padding: '3px 14px',
    background: 'var(--ivory-white)',
    color: gunmetal,
    border: `3px solid ${gunmetal}`,
    borderRadius: corners,
    boxShadow: `3px 3px 0 ${gunmetal}`,
    fontFamily: 'var(--font-comic)',
    fontSize: 18,
    letterSpacing: 1,
  },
  hint: {
    fontSize: 14,
    color: 'var(--air-force-blue)',
  },
  disabled: {
    opacity: 0.5,
  },
  track: {
    height: 14,
    padding: 2,
    background: '#fff',
    border: `2px solid ${gunmetal}`,
    borderRadius: corners,
    overflow: 'hidden',
  },
  fill: {
    height: '100%',
    background: 'repeating-linear-gradient(-45deg, var(--air-force-blue) 0 8px, #7d9dba 8px 16px)',
    borderRadius: 6,
    transition: 'width 120ms',
  },
  done: {
    fontSize: 15,
    color: 'var(--air-force-blue)',
  },
};
