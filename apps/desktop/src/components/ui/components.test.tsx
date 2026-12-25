import { act, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { X } from 'lucide-react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { expectNoAxeViolations } from '../../test/axe';
import { BrandMark } from './Brand';
import { Button, IconButton } from './Button';
import { Disclosure, InfoButton, InfoText, useDisclosure } from './Disclosure';
import { EmptyState } from './EmptyState';
import { PaperActions, PaperButton, PaperNote, PaperSays, PaperSlip } from './Paper';
import { ProviderMark } from './ProviderMark';
import { SkeletonList } from './Skeleton';
import { DemoTag, StatusTag } from './StatusTag';
import { TOAST_DURATION_MS, ToastProvider, useToast } from './Toast';
import { Tooltip } from './Tooltip';

afterEach(() => {
  vi.useRealTimers();
});

describe('Button', () => {
  it('stays focusable when disabled but ignores clicks', async () => {
    const onClick = vi.fn();
    const user = userEvent.setup();
    render(
      <Button disabled onClick={onClick}>
        Oturuma git
      </Button>,
    );
    const button = screen.getByRole('button', { name: 'Oturuma git' });
    expect(button).toHaveAttribute('aria-disabled', 'true');
    expect(button).not.toBeDisabled();
    await user.click(button);
    expect(onClick).not.toHaveBeenCalled();
  });

  it('names icon buttons by their action', () => {
    render(<IconButton icon={X} label="Paneli kapat" />);
    expect(screen.getByRole('button', { name: 'Paneli kapat' })).toBeInTheDocument();
  });
});

describe('ProviderMark and status', () => {
  it('provider marks are decorative and differ by their drawing, not only by colour', () => {
    const { container } = render(
      <>
        <ProviderMark provider="claude" />
        <ProviderMark provider="codex" surface="paper" />
      </>,
    );
    const marks = container.querySelectorAll('[aria-hidden="true"]');
    expect(marks[0]).toHaveClass('pmark', 'pmark-claude');
    expect(marks[1]).toHaveClass('pmark-paper', 'pmark-codex');
    const drawing = (mark?: Element) => mark?.querySelector('path')?.getAttribute('d');
    expect(drawing(marks[0])).not.toBe(drawing(marks[1]));
  });

  it('status tags always carry text, including last-known and unread', () => {
    const { container } = render(
      <>
        <StatusTag kind="review" lastKnown />
        <StatusTag kind="permission" unread />
        <StatusTag kind="activity" activityCategory="Dosya düzenleme" />
        <DemoTag />
      </>,
    );
    const tags = container.querySelectorAll('.status-tag');
    expect(tags[0]).toHaveTextContent('İncelemeye hazır, son bilinen');
    expect(tags[0]?.querySelector('.status-icon-ring')).not.toBeNull();
    expect(tags[1]).toHaveTextContent('İzin bekliyor, okunmamış bildirim var');
    expect(tags[2]).toHaveTextContent('Son etkinlik: Dosya düzenleme');
    expect(screen.getByText('Demo')).toBeInTheDocument();
  });
});

describe('Tooltip', () => {
  it('describes its trigger, shows on focus and hides on Esc', async () => {
    const user = userEvent.setup();
    render(
      <Tooltip content="Kısa ipucu">
        <button type="button">Bilgi</button>
      </Tooltip>,
    );
    const button = screen.getByRole('button', { name: 'Bilgi' });
    const tooltip = screen.getByRole('tooltip', { hidden: true });
    expect(button).toHaveAttribute('aria-describedby', tooltip.id);
    expect(tooltip).not.toBeVisible();
    await user.tab();
    expect(tooltip).toBeVisible();
    expect(button).toHaveAccessibleDescription('Kısa ipucu');
    await user.keyboard('{Escape}');
    expect(tooltip).not.toBeVisible();
  });

  it('shows on hover only after a delay', () => {
    vi.useFakeTimers();
    render(
      <Tooltip content="Kısa ipucu">
        <button type="button">Bilgi</button>
      </Tooltip>,
    );
    const button = screen.getByRole('button');
    const tooltip = screen.getByRole('tooltip', { hidden: true });
    fireEvent.pointerEnter(button);
    act(() => vi.advanceTimersByTime(300));
    expect(tooltip).not.toBeVisible();
    act(() => vi.advanceTimersByTime(250));
    expect(tooltip).toBeVisible();
    fireEvent.pointerLeave(button);
    expect(tooltip).not.toBeVisible();
  });
});

describe('Disclosure and info button', () => {
  function StatusInfo() {
    const { triggerProps, panelProps } = useDisclosure();
    return (
      <>
        <InfoButton question="Bu durum ne kadar güncel?" {...triggerProps} />
        <InfoText {...panelProps}>Durum son alınan olaya dayanır.</InfoText>
      </>
    );
  }

  it('info button toggles its text and reports aria-expanded', async () => {
    const user = userEvent.setup();
    render(<StatusInfo />);
    const button = screen.getByRole('button', { name: 'Bu durum ne kadar güncel?' });
    const text = screen.getByText('Durum son alınan olaya dayanır.');
    expect(button).toHaveAttribute('aria-expanded', 'false');
    expect(button).toHaveAttribute('aria-controls', text.id);
    expect(text).not.toBeVisible();
    await user.click(button);
    expect(button).toHaveAttribute('aria-expanded', 'true');
    expect(text).toBeVisible();
  });

  it('disclosure shows and hides its section', async () => {
    const user = userEvent.setup();
    render(
      <Disclosure summary="Kapatılanlar · 1">
        <p>içerik</p>
      </Disclosure>,
    );
    const button = screen.getByRole('button', { name: 'Kapatılanlar · 1' });
    expect(screen.getByText('içerik')).not.toBeVisible();
    await user.click(button);
    expect(screen.getByText('içerik')).toBeVisible();
    await user.click(button);
    expect(screen.getByText('içerik')).not.toBeVisible();
  });
});

describe('Toast', () => {
  function CopyButton() {
    const toast = useToast();
    return (
      <button type="button" onClick={() => toast.show('Oturum kimliği kopyalandı')}>
        kopyala
      </button>
    );
  }

  it('announces politely and closes after 6 s, paused while hovered', () => {
    vi.useFakeTimers();
    render(
      <ToastProvider>
        <CopyButton />
      </ToastProvider>,
    );
    expect(screen.getByRole('status')).toHaveAttribute('aria-live', 'polite');
    fireEvent.click(screen.getByRole('button', { name: 'kopyala' }));
    const toast = screen.getByText('Oturum kimliği kopyalandı').parentElement as HTMLElement;
    fireEvent.pointerEnter(toast);
    act(() => vi.advanceTimersByTime(TOAST_DURATION_MS + 1000));
    expect(screen.getByText('Oturum kimliği kopyalandı')).toBeInTheDocument();
    fireEvent.pointerLeave(toast);
    act(() => vi.advanceTimersByTime(TOAST_DURATION_MS));
    expect(screen.queryByText('Oturum kimliği kopyalandı')).not.toBeInTheDocument();
  });

  it('keeps at most three messages and can be closed by hand', () => {
    render(
      <ToastProvider>
        <CopyButton />
      </ToastProvider>,
    );
    const copy = screen.getByRole('button', { name: 'kopyala' });
    for (let i = 0; i < 4; i += 1) fireEvent.click(copy);
    expect(screen.getAllByText('Oturum kimliği kopyalandı')).toHaveLength(3);
    for (const close of screen.getAllByRole('button', { name: 'Mesajı kapat' })) {
      fireEvent.click(close);
    }
    expect(screen.queryByText('Oturum kimliği kopyalandı')).not.toBeInTheDocument();
  });

  it('throws a clear error outside the provider', () => {
    const spy = vi.spyOn(console, 'error').mockImplementation(() => {});
    expect(() => render(<CopyButton />)).toThrow('useToast must be used inside <ToastProvider>');
    spy.mockRestore();
  });
});

describe('Paper', () => {
  it('a note with an action is a button carrying tone and tilt classes', () => {
    const onOpen = vi.fn();
    render(
      <PaperNote
        tone="lavender"
        index={4}
        provider="codex"
        title="notlar-api"
        says="Sana bir sorusu var."
        status="question"
        time="11:52"
        onOpen={onOpen}
      />,
    );
    const note = screen.getByRole('button', { name: /notlar-api/ });
    expect(note).toHaveClass('paper-note', 'paper-lavender', 'paper-tilt-1');
    expect(note).toHaveTextContent('Yanıtını bekliyor');
    expect(note).toHaveTextContent('11:52');
    fireEvent.click(note);
    expect(onOpen).toHaveBeenCalledOnce();
  });

  it('a note without an action is not interactive', () => {
    render(<PaperNote tone="peach" provider="claude" title="klauvie" status="permission" />);
    expect(screen.queryByRole('button')).not.toBeInTheDocument();
    expect(screen.getByText('İzin bekliyor')).toBeInTheDocument();
  });

  it('slip actions are plain buttons', () => {
    render(
      <PaperSlip tone="cream">
        <PaperSays>İznini bekliyor.</PaperSays>
        <PaperActions>
          <PaperButton>Okundu</PaperButton>
          <PaperButton>Kapat</PaperButton>
        </PaperActions>
      </PaperSlip>,
    );
    expect(screen.getByRole('button', { name: 'Okundu' })).toHaveAttribute('type', 'button');
    expect(screen.getByRole('button', { name: 'Kapat' })).toBeInTheDocument();
  });
});

describe('Brand, empty state and skeleton', () => {
  it('compact brand keeps the name for assistive tech', () => {
    render(<BrandMark compact />);
    expect(screen.getByText('klauvie')).toHaveClass('sr-only');
  });

  it('skeleton is a labelled busy status', () => {
    render(<SkeletonList label="Oturumlar yükleniyor" />);
    expect(screen.getByRole('status')).toHaveAttribute('aria-busy', 'true');
    expect(screen.getByRole('status')).toHaveTextContent('Oturumlar yükleniyor');
  });

  it('the composite has no axe violations', async () => {
    const { container } = render(
      <ToastProvider>
        <BrandMark />
        <Button variant="primary">Paneli aç</Button>
        <StatusTag kind="review" lastKnown />
        <EmptyState
          title="Bu filtreyle eşleşen oturum yok."
          action={<Button>Filtreyi temizle</Button>}
        />
        <PaperNote
          tone="peach"
          provider="claude"
          title="klauvie"
          status="permission"
          onOpen={() => {}}
        />
        <SkeletonList label="Oturumlar yükleniyor" />
      </ToastProvider>,
    );
    await expectNoAxeViolations(container);
  });
});
