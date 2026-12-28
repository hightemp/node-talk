// Semantic icon registry (T-704, FR-IC2). Components use these names,
// never icon-set paths. Lucide is primary; Tabler fills gaps.
import Send from '~icons/lucide/send';
import Paperclip from '~icons/lucide/paperclip';
import Camera from '~icons/lucide/camera';
import Search from '~icons/lucide/search';
import Settings from '~icons/lucide/settings';
import MessageCircle from '~icons/lucide/message-circle';
import ArrowLeftRight from '~icons/lucide/arrow-left-right';
import ScrollText from '~icons/lucide/scroll-text';
import UserPlus from '~icons/lucide/user-plus';
import User from '~icons/lucide/user';
import X from '~icons/lucide/x';
import Copy from '~icons/lucide/copy';
import List from '~icons/lucide/list';
import LayoutGrid from '~icons/lucide/layout-grid';
import EllipsisVertical from '~icons/lucide/ellipsis-vertical';
import Check from '~icons/lucide/check';
import CheckCheck from '~icons/lucide/check-check';
import Clock from '~icons/lucide/clock';
import CircleAlert from '~icons/lucide/circle-alert';
import Lock from '~icons/lucide/lock';
import LockOpen from '~icons/lucide/lock-open';
import ShieldCheck from '~icons/lucide/shield-check';
import ShieldAlert from '~icons/lucide/shield-alert';
import Ban from '~icons/lucide/ban';
import Trash2 from '~icons/lucide/trash-2';
import Pencil from '~icons/lucide/pencil';
import Reply from '~icons/lucide/reply';
import Download from '~icons/lucide/download';
import Upload from '~icons/lucide/upload';
import Pause from '~icons/lucide/pause';
import Play from '~icons/lucide/play';
import Folder from '~icons/lucide/folder';
import FolderOpen from '~icons/lucide/folder-open';
import File from '~icons/lucide/file';
import Image from '~icons/lucide/image';
import Smile from '~icons/lucide/smile';
import ChevronLeft from '~icons/lucide/chevron-left';
import ChevronRight from '~icons/lucide/chevron-right';
import ChevronDown from '~icons/lucide/chevron-down';
import ChevronUp from '~icons/lucide/chevron-up';
import ZoomIn from '~icons/lucide/zoom-in';
import ZoomOut from '~icons/lucide/zoom-out';
import ArrowDown from '~icons/lucide/arrow-down';
import Menu from '~icons/lucide/menu';
import Sun from '~icons/lucide/sun';
import Moon from '~icons/lucide/moon';
import Monitor from '~icons/lucide/monitor';
import Bell from '~icons/lucide/bell';
import BellOff from '~icons/lucide/bell-off';
import Pin from '~icons/lucide/pin';
import VolumeX from '~icons/lucide/volume-x';
import Wifi from '~icons/lucide/wifi';
import WifiOff from '~icons/lucide/wifi-off';
import Info from '~icons/lucide/info';
import Keyboard from '~icons/lucide/keyboard';
import Palette from '~icons/lucide/palette';
import Languages from '~icons/lucide/languages';
import RefreshCw from '~icons/lucide/refresh-cw';
import ExternalLink from '~icons/lucide/external-link';
import Eye from '~icons/lucide/eye';
import EyeOff from '~icons/lucide/eye-off';
import Plus from '~icons/lucide/plus';
import SlidersHorizontal from '~icons/lucide/sliders-horizontal';
import CircleCheck from '~icons/lucide/circle-check';
import LogOut from '~icons/lucide/log-out';
import Server from '~icons/lucide/server';
import WindowMinimize from '~icons/tabler/minus';
import WindowMaximize from '~icons/tabler/square';
import WindowRestore from '~icons/tabler/squares';
import WindowClose from '~icons/tabler/x';

export const ICONS = {
	send: Send,
	attach: Paperclip,
	camera: Camera,
	search: Search,
	settings: Settings,
	chats: MessageCircle,
	transfers: ArrowLeftRight,
	events: ScrollText,
	'add-peer': UserPlus,
	peer: User,
	close: X,
	copy: Copy,
	list: List,
	grid: LayoutGrid,
	more: EllipsisVertical,
	'status-sent': Check,
	'status-delivered': CheckCheck,
	'status-read': CheckCheck,
	'status-pending': Clock,
	'status-failed': CircleAlert,
	encrypted: Lock,
	unencrypted: LockOpen,
	trusted: ShieldCheck,
	'key-changed': ShieldAlert,
	block: Ban,
	delete: Trash2,
	edit: Pencil,
	reply: Reply,
	download: Download,
	upload: Upload,
	pause: Pause,
	resume: Play,
	folder: Folder,
	'folder-open': FolderOpen,
	file: File,
	image: Image,
	emoji: Smile,
	back: ChevronLeft,
	forward: ChevronRight,
	expand: ChevronDown,
	'match-prev': ChevronUp,
	'match-next': ChevronDown,
	'zoom-in': ZoomIn,
	'zoom-out': ZoomOut,
	'jump-latest': ArrowDown,
	menu: Menu,
	'theme-light': Sun,
	'theme-dark': Moon,
	'theme-system': Monitor,
	notifications: Bell,
	dnd: BellOff,
	pin: Pin,
	mute: VolumeX,
	online: Wifi,
	offline: WifiOff,
	info: Info,
	shortcuts: Keyboard,
	appearance: Palette,
	language: Languages,
	refresh: RefreshCw,
	'external-link': ExternalLink,
	show: Eye,
	hide: EyeOff,
	add: Plus,
	tune: SlidersHorizontal,
	success: CircleCheck,
	quit: LogOut,
	network: Server,
	'window-minimize': WindowMinimize,
	'window-maximize': WindowMaximize,
	'window-restore': WindowRestore,
	'window-close': WindowClose
} as const;

export type IconName = keyof typeof ICONS;
