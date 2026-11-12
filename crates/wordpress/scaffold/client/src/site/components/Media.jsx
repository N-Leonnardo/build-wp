// An image from the media library, with its sizes for responsive loading.
export default function Media({ media, className, sizes = '(max-width: 1200px) 100vw, 1200px', size }) {
  if (!media?.url) return null;
  const variants = Object.values(media.sizes ?? {}).filter((s) => s?.url && s.width);
  const srcSet = variants.length ? [...variants.map((s) => `${s.url} ${s.width}w`), media.width ? `${media.url} ${media.width}w` : null].filter(Boolean).join(', ') : undefined;
  const src = size && media.sizes?.[size]?.url ? media.sizes[size].url : media.url;
  return (
    <figure className={className}>
      <img src={src} srcSet={srcSet} sizes={srcSet ? sizes : undefined} alt={media.alt ?? ''} width={media.width} height={media.height} loading="lazy" decoding="async" />
    </figure>
  );
}
