import updateCacheText from './update-cache-text.json' with { type: 'json' };

export { storageGroups, type StorageGroup, type StorageRow, type StorageCommand, type StorageAction } from './storage-contract.ts';

export function formatStorage(bytes: number, locale: string, partial = false) {
  if (partial && !bytes) return '—';
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let unit = 0;
  while (bytes >= 1024 && unit < units.length - 1) {
    bytes /= 1024;
    unit++;
  }
  const known = partial ? Math.floor(bytes * 10) / 10 : bytes;
  return (partial ? '≥ ' : '') + known.toLocaleString(locale, { maximumFractionDigits: 1 }) + ' ' + units[unit];
}

export const storageText = {
  'vi-VN': {
    ...updateCacheText['vi-VN'],
    title: 'Lưu trữ và bộ nhớ đệm', projects: 'Dự án và tư liệu', models: 'Trọng số cục bộ MiniMax H3 và OpenSkydive', templates: 'Bộ đệm gói mẫu',
    vision: 'Bộ đệm nhận diện khuôn mặt', logs: 'Nhật ký ứng dụng và H3', crashes: 'Dữ liệu sự cố',
    refresh: 'Làm mới', open: 'Mở thư mục', cancel: 'Hủy', clean: 'Dọn', remove: 'Xóa trọng số', scanning: 'Đang tính dung lượng…',
    partial: 'Một số tệp không đọc được hoặc được bảo vệ', failure: 'Thao tác chưa hoàn tất. Hãy dừng mô hình cục bộ, làm mới rồi thử lại.',
    hint: 'Dự án chỉ tính các thư mục trên máy này. Chỉ dọn tệp đã nhận diện, không đi theo liên kết tượng trưng.',
    warning: 'Không thể hoàn tác.', modelWarning: 'Các tệp mô hình MiniMax H3 và OpenSkydive trên máy sẽ bị xóa và phải tải lại khi dùng. Liên kết ổ ngoài và thư mục mô hình tùy chỉnh được giữ lại.',
  },
  'en-US': {
    ...updateCacheText['en-US'],
    title: 'Storage and cache', projects: 'Projects and media', models: 'Local MiniMax H3 and OpenSkydive weights', templates: 'Template bundles',
    vision: 'Face detection cache', logs: 'App and H3 logs', crashes: 'Crash dumps',
    refresh: 'Refresh', open: 'Open folder', cancel: 'Cancel', clean: 'Clear', remove: 'Delete weights', scanning: 'Calculating storage…',
    partial: 'Some files are protected or unreadable', failure: 'Operation incomplete. Stop local model tasks, refresh and try again.',
    hint: 'Projects include only the local projects folder. Cleanup skips links and unrecognized files.',
    warning: 'This cannot be undone.', modelWarning: 'This deletes local MiniMax H3 and OpenSkydive model files. Download them again to use them. Linked and custom model folders are preserved.',
  },
};
