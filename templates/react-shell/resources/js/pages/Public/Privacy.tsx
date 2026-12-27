import { LegalDocumentView } from '@/components/public/LegalDocumentView';
import type { LegalDocumentProps } from '@/types/pages';

export default function Privacy(props: LegalDocumentProps) {
  return <LegalDocumentView document={props} kind="privacy" />;
}
